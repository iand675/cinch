//! CLI subcommands `cinch meta schema|query|inspect|explain|stats|diff`.
//!
//! Each command checks the named file exactly once, then asks the same fixed
//! point the compiler just computed. `schema` reads the engine's table
//! registry; `query`, `inspect` and `explain` read the converged tables and
//! the retained `ProvenanceArena`; `stats` reads `meta/rule-stats`; `diff`
//! compares two fixed points, either two `.cpk` artifacts or one source file
//! at two git revisions.
//!
//! The checker only retains that state when `StagingCx::meta_inspection` is
//! set, so ordinary compilations never pay for it.

use crate::driver;
use crate::lexer;
use crate::meta_eval::{DerivationTrace, MetaEngine, MetaLimits, ProvenanceArena};
use crate::meta_plan::{CompiledRulePlan, MetaExpr, RelPlan, VarId};
use crate::meta_stratify::Stratum;
use crate::meta_tables::{
    cmp_meta_slice, coerce_meta_value_for_col, rel_meta_eq, ColumnSchema, LatticeKind,
    MetaValue, PopulationMode, TableId, TableRegistry, TableSchema, TableStep,
    DEFAULT_WIDEN_AFTER,
};
use crate::{Error, Result};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// The fixed point the checker computed, retained for `cinch meta` inspection.
///
/// Plain data rather than a live `MetaEngine`: the engine borrows the
/// registry it was built from, so keeping it would mean leaking the registry
/// for the lifetime of the process. The converged rows, the provenance arena
/// and the rule plans are enough to answer every inspection question, and a
/// short-lived engine is rebuilt only when a query needs to evaluate a plan.
#[derive(crate::Snap)]
pub struct MetaInspection {
    pub registry: TableRegistry,
    pub rules: Vec<CompiledRulePlan>,
    pub strata: Vec<Stratum>,
    /// Rows per canonical table name, in canonical order. A lattice row is its
    /// key columns followed by the joined cell value.
    pub tables: HashMap<String, Vec<Vec<MetaValue>>>,
    /// First-derivation witness per `(table, row id)`, where a row id is the
    /// row's index in `tables`.
    pub provenance: ProvenanceArena,
}

impl MetaInspection {
    fn rows(&self, table: &TableSchema) -> &[Vec<MetaValue>] {
        self.tables
            .get(&table.canonical_name)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The first derivation of row `index` of `table`, if the checker recorded one.
    fn trace(&self, table: TableId, index: usize) -> Option<DerivationTrace> {
        let entry = self
            .provenance
            .by_table
            .get(&table)?
            .get(index)?
            .as_ref()
            .copied()
            .or_else(|| self.provenance.lattice_entries.get(&(table, index as u32)).copied())?;
        Some(self.provenance.resolve_entry(entry))
    }

    /// A converged row by row id, decoded as the snapshot stores it.
    fn row_by_id(&self, table: TableId, row_id: u32) -> Option<&Vec<MetaValue>> {
        let name = &self.registry.get_by_id(table)?.canonical_name;
        self.tables.get(name)?.get(row_id as usize)
    }

    /// The per-step row counts of `rule_name`'s `do` body, with up to three
    /// sample rows per step.
    ///
    /// Each statement's count is its prefix plan evaluated against the
    /// converged tables: that is exactly the set of rows flowing into the
    /// statement's own `insert`/`guard`. Evaluating a prefix re-reads the
    /// final tables, so a recursive rule's later iterations are not
    /// replayed; the count is the fixed point's, which is what an editor
    /// hover wants.
    pub fn rule_steps(&self, rule_name: &str) -> Vec<crate::meta_lsp::RuleStep> {
        let Some(rule) = self
            .rules
            .iter()
            .find(|r| r.name == rule_name || format!("{}.{}", r.module, r.name) == rule_name)
        else {
            return Vec::new();
        };
        if rule.steps.is_empty() {
            return Vec::new();
        }
        let mut engine = self.query_engine();
        let mut evaluator = crate::meta_eval::NoopMetaFnEvaluator;
        let mut out = Vec::new();
        for (index, (span, prefix)) in rule.steps.iter().enumerate() {
            // A statement's own output is the next statement's input; the
            // last statement's is the rule's final plan.
            let plan = match rule.steps.get(index + 1) {
                Some((_, next)) => next,
                None => &rule.plan,
            };
            let _ = prefix;
            let Some(rows) = engine.plan_row_count(plan, &mut evaluator) else {
                continue;
            };
            let samples = engine
                .plan_sample_rows(plan, 3, &mut evaluator)
                .into_iter()
                .map(|row| {
                    row.iter()
                        .map(render_value)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .collect();
            out.push(crate::meta_lsp::RuleStep {
                line: span.line(),
                rows,
                samples,
            });
        }
        out
    }

    /// A throwaway engine holding the converged rows, for one query.
    ///
    /// Rows are inserted in snapshot order, so row ids and lattice key ids in
    /// the temporary engine match the ones the provenance arena recorded.
    fn query_engine(&self) -> MetaEngine<'_> {
        let mut engine = MetaEngine::new(&self.registry, MetaLimits::default());
        for schema in self.registry.all_schemas() {
            let Some(rows) = self.tables.get(&schema.canonical_name) else {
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
                        lexer::Span::new(1, 1),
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
}

const META_CLI_USAGE: &str = "\
usage:
  cinch meta schema [--json] <file.cinch>
      every meta/*, compiler/* and user table/lattice: fields, types, keys,
      constraints and indices
  cinch meta query '<do-expr>' [--format table|json|csv] <file.cinch>
      run a read-only one-line `do` query against the converged tables
  cinch meta inspect <scope/Table> [--filter key=val] <file.cinch>
      pretty-print a converged table or lattice in canonical order
  cinch meta explain <Table> <key-or-row> <file.cinch>
      print the derivation proof tree for why that row or cell exists
  cinch meta stats [--explain-plan <rule>] <file.cinch>
      per-stratum iteration and row counts, join order, and elapsed ms
  cinch meta diff <base>..<head> <file.cinch>
      semantic diff of the converged tables between two git revisions
";

/// Entry point for `cinch meta <schema|query|inspect|explain|stats|diff> ...`.
pub fn cli(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        None | Some("-h") | Some("--help") | Some("help") => {
            print!("{META_CLI_USAGE}");
            0
        }
        Some("schema") => run(args, "schema", schema_cli),
        Some("query") => run(args, "query", query_cli),
        Some("inspect") => run(args, "inspect", inspect_cli),
        Some("explain") => run(args, "explain", explain_cli),
        Some("stats") => run(args, "stats", stats_cli),
        Some("diff") => run(args, "diff", diff_cli),
        Some(other) => {
            eprintln!("cinch meta: unknown subcommand `{other}`");
            eprint!("{META_CLI_USAGE}");
            2
        }
    }
}

fn run(args: &[String], name: &str, body: fn(&[String]) -> Result<String>) -> i32 {
    match body(&args[1..]) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(error) => {
            eprintln!("cinch meta {name}: {error}");
            1
        }
    }
}

// ------------------------------------------------------------------ argument parsing

/// One parsed `cinch meta` command line: positional words plus valued flags.
struct Args {
    positionals: Vec<String>,
    flags: BTreeMap<String, Option<String>>,
}

impl Args {
    /// Split `raw` into positionals and flags. Flags listed in `valued` take
    /// the following word as their value; every other `--` word is a switch.
    fn parse(raw: &[String], valued: &[&str]) -> Result<Args> {
        let mut positionals = Vec::new();
        let mut flags: BTreeMap<String, Option<String>> = BTreeMap::new();
        let mut i = 0;
        while i < raw.len() {
            let word = &raw[i];
            if let Some(rest) = word.strip_prefix("--") {
                if let Some((key, value)) = rest.split_once('=') {
                    flags.insert(key.to_string(), Some(value.to_string()));
                } else if valued.contains(&rest) {
                    let value = raw
                        .get(i + 1)
                        .ok_or_else(|| Error::plain(format!("`--{rest}` needs a value")))?;
                    flags.insert(rest.to_string(), Some(value.clone()));
                    i += 1;
                } else {
                    flags.insert(rest.to_string(), None);
                }
            } else if word.starts_with('-') && word.len() > 1 {
                return Err(Error::plain(format!("unknown option `{word}`")));
            } else {
                positionals.push(word.clone());
            }
            i += 1;
        }
        Ok(Args { positionals, flags })
    }

    fn has(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.flags.get(name).and_then(|v| v.as_deref())
    }
}

// ------------------------------------------------------------------ loading

/// Check `path` once and hand back the retained fixed point.
pub fn load_inspection(path: &Path) -> Result<MetaInspection> {
    let capture = std::sync::Arc::new(std::sync::Mutex::new(None));
    driver::check_for_meta_inspection(path, capture.clone())?;
    let taken = capture.lock().unwrap_or_else(|e| e.into_inner()).take();
    taken.ok_or_else(|| {
        Error::plain(format!(
            "{}: no meta fixed point was produced to inspect",
            path.display()
        ))
    })
}

// ------------------------------------------------------------------ schema

fn schema_cli(raw: &[String]) -> Result<String> {
    let args = Args::parse(raw, &[])?;
    let file = args
        .positionals
        .first()
        .ok_or_else(|| Error::plain("usage: cinch meta schema [--json] <file.cinch>"))?;
    let inspection = load_inspection(Path::new(file))?;
    if args.has("json") {
        Ok(render_schema_json(&inspection.registry))
    } else {
        Ok(render_schema_text(&inspection.registry))
    }
}

fn render_schema_text(registry: &TableRegistry) -> String {
    let mut lines = Vec::new();
    for schema in sorted_schemas(registry) {
        lines.push(format!(
            "{} ({}, {}, step {})",
            schema.canonical_name,
            schema.kind.as_str(),
            pop_mode_name(&schema.pop_mode),
            step_name(schema.step),
        ));
        for column in &schema.columns {
            let mut notes = Vec::new();
            if schema.key_columns.iter().any(|k| k == &column.name) {
                notes.push("key");
            } else if column.indexed {
                notes.push("indexed");
            }
            lines.push(format!(
                "  {}{}: {}",
                column.name,
                if notes.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", notes.join(", "))
                },
                column.col_type.display_name()
            ));
        }
        if let Some(spec) = &schema.lattice {
            lines.push(format!("  join: {}", lattice_kind_name(&spec.kind)));
            if spec.widen_after != DEFAULT_WIDEN_AFTER {
                lines.push(format!("  widen-after: {}", spec.widen_after));
            }
            if spec.check_conflicts {
                lines.push("  check-conflicts: yes".to_string());
            }
        }
        for check in &schema.check_constraints {
            lines.push(format!("  check ({}): {}", check.expr_text, check.message));
        }
        for fk in &schema.foreign_keys {
            let target = if fk.target_cols.is_empty() {
                fk.target_table.clone()
            } else {
                format!("{}({})", fk.target_table, fk.target_cols.join(", "))
            };
            lines.push(format!(
                "  foreign-key ({}) -> {target}",
                fk.local_cols.join(", ")
            ));
        }
        if schema.is_private {
            lines.push("  private".to_string());
        }
        if let Some(badge) = &schema.lsp_badge {
            lines.push(format!("  lsp-badge: {badge}"));
        }
    }
    lines.join("\n")
}

fn render_schema_json(registry: &TableRegistry) -> String {
    let mut tables = Vec::new();
    for schema in sorted_schemas(registry) {
        let columns: Vec<serde_json::Value> = schema
            .columns
            .iter()
            .map(|c| {
                serde_json::json!({
                    "name": c.name,
                    "type": c.col_type.display_name(),
                    "index": c.index,
                    "indexed": c.indexed,
                    "key": schema.key_columns.iter().any(|k| k == &c.name),
                })
            })
            .collect();
        let lattice = schema.lattice.as_ref().map(|spec| {
            serde_json::json!({
                "join": lattice_kind_name(&spec.kind),
                "widen_after": spec.widen_after,
                "check_conflicts": spec.check_conflicts,
            })
        });
        let checks: Vec<serde_json::Value> = schema
            .check_constraints
            .iter()
            .map(|c| serde_json::json!({ "expr": c.expr_text, "message": c.message }))
            .collect();
        let foreign_keys: Vec<serde_json::Value> = schema
            .foreign_keys
            .iter()
            .map(|fk| {
                serde_json::json!({
                    "local": fk.local_cols,
                    "target_table": fk.target_table,
                    "target_columns": fk.target_cols,
                })
            })
            .collect();
        tables.push(serde_json::json!({
            "name": schema.canonical_name,
            "kind": schema.kind.as_str(),
            "population": pop_mode_name(&schema.pop_mode),
            "step": step_name(schema.step),
            "columns": columns,
            "key_columns": schema.key_columns,
            "checks": checks,
            "foreign_keys": foreign_keys,
            "lattice": lattice,
            "private": schema.is_private,
            "lsp_badge": schema.lsp_badge,
        }));
    }
    let doc = serde_json::json!({ "tables": tables });
    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_string())
}

fn sorted_schemas(registry: &TableRegistry) -> Vec<&TableSchema> {
    let mut out: Vec<_> = registry.all_schemas().iter().collect();
    out.sort_by(|a, b| a.canonical_name.cmp(&b.canonical_name));
    out
}

fn step_name(step: TableStep) -> &'static str {
    match step {
        TableStep::Step1Parse => "1-parse",
        TableStep::Step2ResolveDerive => "2-resolve-derive",
        TableStep::Step3CoreLint => "3-core-lint",
        TableStep::Step4World => "4-world",
    }
}

fn pop_mode_name(mode: &PopulationMode) -> &'static str {
    match mode {
        PopulationMode::Eager => "eager",
        PopulationMode::DemandDriven => "demand-driven",
        PopulationMode::WritableSink(_) => "writable-sink",
        PopulationMode::UserDefined => "user-defined",
    }
}

#[crate::grows_stack]
fn lattice_kind_name(kind: &LatticeKind) -> String {
    match kind {
        LatticeKind::BoolOr => "BoolOr".into(),
        LatticeKind::BoolAnd => "BoolAnd".into(),
        LatticeKind::MaxNat => "Max Nat".into(),
        LatticeKind::MinNat => "Min Nat".into(),
        LatticeKind::Set { elem_type, .. } => format!("Set {}", elem_type.display_name()),
        LatticeKind::Map {
            key_type,
            val_lattice,
        } => format!(
            "Map {} {}",
            key_type.display_name(),
            lattice_kind_name(val_lattice)
        ),
        LatticeKind::Const { val_type, .. } => format!("Const {}", val_type.display_name()),
        LatticeKind::Priority {
            prio_type,
            val_type,
        } => format!(
            "Priority {} {}",
            prio_type.display_name(),
            val_type.display_name()
        ),
        LatticeKind::ProductRecord { fields } => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(name, k)| format!("{name}: {}", lattice_kind_name(k)))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
        LatticeKind::Interval => "Interval".into(),
        LatticeKind::Custom { type_name, .. } => type_name.clone(),
    }
}

// ------------------------------------------------------------------ query

#[derive(Clone, Copy, PartialEq, Eq)]
enum QueryFormat {
    Table,
    Json,
    Csv,
}

fn query_cli(raw: &[String]) -> Result<String> {
    let args = Args::parse(raw, &["format"])?;
    let format = match args.value("format").unwrap_or("table") {
        "table" => QueryFormat::Table,
        "json" => QueryFormat::Json,
        "csv" => QueryFormat::Csv,
        other => {
            return Err(Error::plain(format!(
                "unknown --format `{other}`; expected table, json or csv"
            )))
        }
    };
    if args.positionals.len() != 2 {
        return Err(Error::plain(
            "usage: cinch meta query '<do-expr>' [--format table|json|csv] <file.cinch>",
        ));
    }
    let source = &args.positionals[0];
    let inspection = load_inspection(Path::new(&args.positionals[1]))?;
    let (columns, rows) = evaluate_query(&inspection, source)?;
    Ok(match format {
        QueryFormat::Table => render_table(&columns, &rows),
        QueryFormat::Json => render_query_json(&columns, &rows),
        QueryFormat::Csv => render_csv(&columns, &rows),
    })
}

/// Lower and run a read-only query against the converged tables.
///
/// The query text is a `do` block or any expression the rule planner accepts
/// as a query body. Nothing is written: a plan that emits into a table is
/// rejected before evaluation.
fn evaluate_query(
    inspection: &MetaInspection,
    source: &str,
) -> Result<(Vec<String>, Vec<Vec<MetaValue>>)> {
    let term = parse_query_term(source)?;
    let (plan, projection) = crate::meta_plan::lower_query_body(&term, &inspection.registry)
        .map_err(|e| Error::plain(format!("query: {}", e.message)))?;
    let writes = plan_writes(&plan);
    if let Some(target) = writes.first() {
        let name = inspection
            .registry
            .get_by_id(*target)
            .map(|s| s.canonical_name.clone())
            .unwrap_or_else(|| format!("table#{}", target.0));
        return Err(Error::plain(format!(
            "this query inserts into `{name}`; `cinch meta query` is read-only"
        )));
    }
    if crate::meta_plan::plan_has_closure(&plan) {
        return Err(Error::plain(
            "query: this query computes values with Cinch code; `cinch meta query` runs only the relational part of a query (draws, keyed lookups, equality guards, aggregates and field projections), so put the computation in a `meta rule` and query the table it fills",
        ));
    }
    let columns = query_columns(&plan, &inspection.registry);
    let mut engine = inspection.query_engine();
    let mut evaluator = crate::meta_eval::NoopMetaFnEvaluator;
    let rows = engine
        .query_rows(&plan, projection, &mut evaluator)
        .map_err(|e| Error::plain(format!("query: {e}")))?;
    Ok((columns, rows))
}

fn parse_query_term(source: &str) -> Result<crate::ast::Term> {
    let tokens = lexer::lex(source).map_err(|e| Error::plain(format!("query: {e}")))?;
    let tokens = crate::layout::layout_expr(tokens)
        .map_err(|e| Error::plain(format!("query: {e}")))?;
    crate::parser::parse_term_tokens(&tokens, &query_fixities())
        .map_err(|e| Error::plain(format!("query: {e}")))
}

/// The operator fixities a one-line query may use.
///
/// A query is not inside a module, so it has no `infixl`/`infix` declarations
/// of its own. The arithmetic and comparison operators every rule body already
/// relies on are declared here at their conventional precedences; anything
/// else has to be written prefix.
fn query_fixities() -> crate::parser::FixityTable {
    use crate::ast::Assoc;
    let mut table = crate::parser::FixityTable::new();
    for (op, assoc, prec) in [
        ("||", Assoc::Right, 2),
        ("&&", Assoc::Right, 3),
        ("==", Assoc::None, 4),
        ("!=", Assoc::None, 4),
        ("/=", Assoc::None, 4),
        ("<", Assoc::None, 4),
        ("<=", Assoc::None, 4),
        (">", Assoc::None, 4),
        (">=", Assoc::None, 4),
        ("<>", Assoc::Right, 5),
        ("+", Assoc::Left, 6),
        ("-", Assoc::Left, 6),
        ("*", Assoc::Left, 7),
        ("/", Assoc::Left, 7),
        ("|>", Assoc::Left, 1),
    ] {
        // A redeclaration that disagrees is a bug in the table above, not a
        // user error, so the result is discarded deliberately.
        let _ = table.insert(op, assoc, prec);
    }
    table
}

/// Tables the plan writes to, in the order the planner recorded them.
fn plan_writes(plan: &RelPlan) -> Vec<TableId> {
    let mut out = Vec::new();
    collect_plan_writes(plan, &mut out);
    out
}

#[crate::grows_stack]
fn collect_plan_writes(plan: &RelPlan, out: &mut Vec<TableId>) {
    match plan {
        RelPlan::EmitTable { input, target, .. } => {
            out.push(*target);
            collect_plan_writes(input, out);
        }
        RelPlan::JoinLattice { input, target, .. } => {
            out.push(*target);
            collect_plan_writes(input, out);
        }
        RelPlan::Scan { .. }
        | RelPlan::LatticeProbe { .. }
        | RelPlan::Empty
        | RelPlan::UnitRow
        | RelPlan::MaterializeRef { .. }
        | RelPlan::WcojJoin { .. }
        | RelPlan::ShortestWitness { .. } => {}
        RelPlan::HashJoin { left, .. } => collect_plan_writes(left, out),
        RelPlan::CrossJoin { left, right } => {
            collect_plan_writes(left, out);
            collect_plan_writes(right, out);
        }
        RelPlan::Filter { input, .. }
        | RelPlan::Let { input, .. }
        | RelPlan::FlatMap { input, .. }
        | RelPlan::SemiJoin { input, .. }
        | RelPlan::AntiJoin { input, .. }
        | RelPlan::GroupBy { input, .. }
        | RelPlan::SortBy { input, .. }
        | RelPlan::ToList { input, .. } => collect_plan_writes(input, out),
        RelPlan::Reach { edge_plan, .. } => collect_plan_writes(edge_plan, out),
    }
}

/// Column headings for a query's result rows.
///
/// A query body's last statement is its projection. When that projection is a
/// record or tuple, the headings are its field names (or the projected field
/// names, for `yield (s.module, s.elab_ms)`); otherwise the rows are unnamed.
#[crate::grows_stack]
fn query_columns(plan: &RelPlan, registry: &TableRegistry) -> Vec<String> {
    match plan {
        RelPlan::Let { expr, .. } | RelPlan::FlatMap { expr, .. } => columns_for_expr(expr),
        RelPlan::EmitTable { target, .. } | RelPlan::JoinLattice { target, .. } => registry
            .get_by_id(*target)
            .map(|s| s.columns.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default(),
        RelPlan::Filter { input, .. }
        | RelPlan::SemiJoin { input, .. }
        | RelPlan::AntiJoin { input, .. }
        | RelPlan::GroupBy { input, .. }
        | RelPlan::SortBy { input, .. }
        | RelPlan::ToList { input, .. } => query_columns(input, registry),
        RelPlan::Scan { table, .. } => registry
            .get_by_id(*table)
            .map(|s| s.columns.iter().map(|c| c.name.clone()).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn columns_for_expr(expr: &MetaExpr) -> Vec<String> {
    match expr {
        MetaExpr::Record { fields, .. } => fields.iter().map(|(n, _)| n.clone()).collect(),
        MetaExpr::Tuple(xs) => xs
            .iter()
            .enumerate()
            .map(|(i, x)| match x {
                MetaExpr::FieldProj { field, .. } => field.clone(),
                _ => format!("column{}", i + 1),
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn render_table(columns: &[String], rows: &[Vec<MetaValue>]) -> String {
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.iter().map(render_value).collect())
        .collect();
    let width = cells
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(columns.len());
    if width == 0 {
        return String::new();
    }
    let mut widths = vec![0usize; width];
    for (i, name) in columns.iter().enumerate() {
        widths[i] = widths[i].max(name.chars().count());
    }
    for row in &cells {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.chars().count());
        }
    }
    let mut lines = Vec::new();
    let header: Vec<String> = (0..width)
        .map(|i| pad(columns.get(i).map(String::as_str).unwrap_or(""), widths[i]))
        .collect();
    lines.push(header.join(" | "));
    lines.push(
        widths
            .iter()
            .map(|w| "-".repeat(*w))
            .collect::<Vec<_>>()
            .join("-+-"),
    );
    for row in &cells {
        let line: Vec<String> = (0..width)
            .map(|i| pad(row.get(i).map(String::as_str).unwrap_or(""), widths[i]))
            .collect();
        lines.push(line.join(" | "));
    }
    lines.join("\n")
}

fn pad(text: &str, width: usize) -> String {
    let mut out = text.to_string();
    for _ in text.chars().count()..width {
        out.push(' ');
    }
    out
}

fn render_query_json(columns: &[String], rows: &[Vec<MetaValue>]) -> String {
    let objects: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            if columns.is_empty() {
                serde_json::Value::Array(row.iter().map(render_value_json).collect())
            } else {
                let mut map = serde_json::Map::new();
                for (i, value) in row.iter().enumerate() {
                    let key = columns
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| format!("column{}", i + 1));
                    map.insert(key, render_value_json(value));
                }
                serde_json::Value::Object(map)
            }
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::Value::Array(objects))
        .unwrap_or_else(|_| "[]".to_string())
}

fn render_csv(columns: &[String], rows: &[Vec<MetaValue>]) -> String {
    let mut lines = Vec::new();
    if !columns.is_empty() {
        lines.push(
            columns
                .iter()
                .map(|c| csv_field(c))
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    for row in rows {
        lines.push(
            row.iter()
                .map(|v| csv_field(&render_value_plain(v)))
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    lines.join("\n")
}

/// Unquoted scalar rendering for CSV: a string cell is its text, not a
/// surface literal, so a reader does not see doubled quotes.
fn render_value_plain(value: &MetaValue) -> String {
    match value {
        MetaValue::String(s) => s.clone(),
        MetaValue::Symbol(s) => s.clone(),
        MetaValue::Unit => String::new(),
        other => render_value(other),
    }
}

fn csv_field(text: &str) -> String {
    if text.contains(',') || text.contains('"') || text.contains('\n') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// JSON rendering of one cell: typed like the canonical encoding but flat
/// enough to read in a terminal.
#[crate::grows_stack]
fn render_value_json(value: &MetaValue) -> serde_json::Value {
    use serde_json::Value as Json;
    match value {
        MetaValue::Unit => Json::Null,
        MetaValue::Bool(b) => Json::Bool(*b),
        MetaValue::Int(i) => Json::Number((*i).into()),
        MetaValue::Nat(n) => match u64::try_from(*n) {
            Ok(n) => Json::Number(n.into()),
            Err(_) => Json::String(n.to_string()),
        },
        MetaValue::Char(c) => Json::String(c.to_string()),
        MetaValue::String(s)
        | MetaValue::Symbol(s)
        | MetaValue::ModulePath(s)
        | MetaValue::TypeId(s)
        | MetaValue::TypeExpr(s)
        | MetaValue::Scheme(s)
        | MetaValue::DeclAst(s)
        | MetaValue::ExprAst(s) => Json::String(s.clone()),
        MetaValue::ExprPattern(s) => Json::String(format!("lhs of {s}")),
        MetaValue::ExprTemplate(s) => Json::String(format!("rhs of {s}")),
        MetaValue::Bytes(bytes) => Json::String(String::from_utf8_lossy(bytes).into_owned()),
        MetaValue::Span(line, col) => Json::String(format!("{line}:{col}")),
        MetaValue::ExpId(id)
        | MetaValue::CoreExprId(id)
        | MetaValue::CoreVarId(id)
        | MetaValue::CoreBlockId(id) => Json::Number((*id).into()),
        MetaValue::Option(inner) => match inner {
            Some(v) => render_value_json(v),
            None => Json::Null,
        },
        MetaValue::List(xs) | MetaValue::Set(xs) | MetaValue::Tuple(xs) => {
            Json::Array(xs.iter().map(render_value_json).collect())
        }
        MetaValue::Map(entries) => Json::Array(
            entries
                .iter()
                .map(|(k, v)| Json::Array(vec![render_value_json(k), render_value_json(v)]))
                .collect(),
        ),
        MetaValue::Record { fields } => {
            let mut map = serde_json::Map::new();
            for (name, v) in fields {
                map.insert(name.clone(), render_value_json(v));
            }
            Json::Object(map)
        }
        MetaValue::Adt { ctor, fields, .. } => {
            let mut map = serde_json::Map::new();
            map.insert("ctor".into(), Json::String(ctor.clone()));
            map.insert(
                "fields".into(),
                Json::Array(fields.iter().map(render_value_json).collect()),
            );
            Json::Object(map)
        }
        MetaValue::Bottom => Json::String("⊥".into()),
        MetaValue::Conflict(a, b) => Json::String(format!(
            "conflict({}, {})",
            render_value(a),
            render_value(b)
        )),
    }
}

// ------------------------------------------------------------------ inspect

fn inspect_cli(raw: &[String]) -> Result<String> {
    let args = Args::parse(raw, &["filter"])?;
    if args.positionals.len() != 2 {
        return Err(Error::plain(
            "usage: cinch meta inspect <scope/Table> [--filter key=val] <file.cinch>",
        ));
    }
    let table_name = &args.positionals[0];
    let inspection = load_inspection(Path::new(&args.positionals[1]))?;
    let schema = resolve_schema(&inspection.registry, table_name)?;
    let filters = parse_filters(args.value("filter"), schema)?;
    let mut rows = inspection.rows(schema).to_vec();
    if !filters.is_empty() {
        rows.retain(|row| {
            filters
                .iter()
                .all(|(idx, want)| row.get(*idx).is_some_and(|v| rel_meta_eq(v, want)))
        });
    }
    sort_rows(&mut rows);
    let columns: Vec<String> = schema.columns.iter().map(|c| c.name.clone()).collect();
    let mut lines = vec![format!("{} ({} rows)", schema.canonical_name, rows.len())];
    lines.push(render_table(&columns, &rows));
    Ok(lines.join("\n"))
}

/// Parse `key=val` filters against `schema` into `(column index, value)` pairs.
/// Values use the same literal syntax a `fact` row does.
fn parse_filters(filter: Option<&str>, schema: &TableSchema) -> Result<Vec<(usize, MetaValue)>> {
    let Some(text) = filter else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for part in text.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (key, raw) = part
            .split_once('=')
            .ok_or_else(|| Error::plain(format!("`--filter {part}` must be `column=value`")))?;
        let key = key.trim();
        let idx = schema.col_index(key).ok_or_else(|| {
            Error::plain(format!(
                "`{}` has no column `{key}`; columns: {}",
                schema.canonical_name,
                schema
                    .columns
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })?;
        let value = parse_literal(raw.trim())
            .ok_or_else(|| Error::plain(format!("cannot read `{}` as a meta value", raw.trim())))?;
        out.push((
            idx,
            coerce_meta_value_for_col(value, &schema.columns[idx].col_type),
        ));
    }
    Ok(out)
}

/// Read a filter literal: quoted string, `'symbol`, integer, `True`/`False`,
/// or a bare word as a symbol.
fn parse_literal(text: &str) -> Option<MetaValue> {
    if let Some(rest) = text.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        return Some(MetaValue::String(rest.to_string()));
    }
    if let Some(rest) = text.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Some(MetaValue::Symbol(rest.to_string()));
    }
    match text {
        "True" | "true" => return Some(MetaValue::Bool(true)),
        "False" | "false" => return Some(MetaValue::Bool(false)),
        "()" | "Unit" => return Some(MetaValue::Unit),
        _ => {}
    }
    if let Ok(v) = text.parse::<i128>() {
        return Some(MetaValue::Int(v));
    }
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '/' | '.' | '-'))
    {
        return Some(MetaValue::Symbol(text.to_string()));
    }
    None
}

fn resolve_schema<'a>(registry: &'a TableRegistry, name: &str) -> Result<&'a TableSchema> {
    registry.lookup(name).ok_or_else(|| {
        Error::plain(format!(
            "unknown meta table or lattice `{name}`; `cinch meta schema` lists every table"
        ))
    })
}

fn sort_rows(rows: &mut [Vec<MetaValue>]) {
    rows.sort_by(|a, b| cmp_meta_slice(a, b));
}

// ------------------------------------------------------------------ explain

fn explain_cli(raw: &[String]) -> Result<String> {
    let args = Args::parse(raw, &[])?;
    if args.positionals.len() != 3 {
        return Err(Error::plain(
            "usage: cinch meta explain <Table> <key-or-row> <file.cinch>",
        ));
    }
    let inspection = load_inspection(Path::new(&args.positionals[2]))?;
    explain_row(&inspection, &args.positionals[0], &args.positionals[1])
}

/// The `meta explain` body, split out so a test can render a deep proof tree on
/// a deliberately small stack without going through the process's own main
/// thread.
pub fn explain_row(
    inspection: &MetaInspection,
    table_name: &str,
    key_or_row: &str,
) -> Result<String> {
    let schema = resolve_schema(&inspection.registry, table_name)?;
    let (index, row) = find_explained_row(inspection.rows(schema), schema, key_or_row)?;
    let trace = inspection.trace(schema.id, index).ok_or_else(|| {
        Error::plain(format!(
            "no derivation recorded for {}({})",
            schema.canonical_name,
            row.iter().map(render_value).collect::<Vec<_>>().join(", ")
        ))
    })?;
    Ok(render_trace(inspection, schema, &row, &trace))
}

/// Resolve `key-or-row` against a converged table: comma-separated literals
/// are matched against the key columns first, then against a row prefix.
fn find_explained_row(
    rows: &[Vec<MetaValue>],
    schema: &TableSchema,
    spec: &str,
) -> Result<(usize, Vec<MetaValue>)> {
    let parts: Vec<&str> = spec
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let wanted: Vec<MetaValue> = parts.iter().filter_map(|p| parse_literal(p)).collect();
    if wanted.is_empty() || wanted.len() != parts.len() {
        return Err(Error::plain(format!(
            "cannot read `{spec}` as a key or row; write it as comma-separated literals"
        )));
    }
    let key_idxs: Vec<usize> = if schema.key_columns.is_empty() {
        (0..wanted.len()).collect()
    } else {
        schema
            .key_columns
            .iter()
            .filter_map(|k| schema.col_index(k))
            .collect()
    };
    let by_key = rows.iter().position(|row| {
        key_idxs.len() == wanted.len()
            && key_idxs
                .iter()
                .zip(wanted.iter())
                .all(|(idx, want)| row.get(*idx).is_some_and(|v| rel_meta_eq(v, want)))
    });
    if let Some(index) = by_key {
        return Ok((index, rows[index].clone()));
    }
    let by_prefix = rows.iter().position(|row| {
        wanted
            .iter()
            .enumerate()
            .all(|(i, want)| row.get(i).is_some_and(|v| rel_meta_eq(v, want)))
    });
    by_prefix
        .map(|index| (index, rows[index].clone()))
        .ok_or_else(|| {
            Error::plain(format!(
                "{} has no row matching `{spec}` ({} rows)",
                schema.canonical_name,
                rows.len()
            ))
        })
}

fn render_trace(
    inspection: &MetaInspection,
    schema: &TableSchema,
    row: &[MetaValue],
    trace: &DerivationTrace,
) -> String {
    let key_len = if schema.key_columns.is_empty() {
        row.len()
    } else {
        schema.key_columns.len()
    };
    let head: Vec<String> = row
        .iter()
        .take(key_len.max(1))
        .map(render_value)
        .collect();
    let mut lines = vec![format!(
        "  {} {}",
        schema.canonical_name,
        head.join(", ")
    )];
    let mut budget = TRACE_LINE_BUDGET;
    render_trace_body(inspection, trace, &mut lines, 4, &mut budget);
    lines.join("\n")
}

/// Deepest indentation a proof tree prints. A 2000-hop chain would otherwise
/// grow each line by five columns per level, so the tree stays readable by
/// holding the left margin and letting the nesting show in the rule order.
const TRACE_MAX_INDENT: usize = 40;

/// Lines a proof tree may print before it stops expanding premises. A deep
/// chain fits easily; a wide fan-out is cut off rather than flooding a
/// terminal.
const TRACE_LINE_BUDGET: usize = 20_000;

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
    let pad = " ".repeat(indent.min(TRACE_MAX_INDENT));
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
            lines.push(format!("{pad}  ... output truncated at the line budget"));
            return;
        }
        let name = inspection
            .registry
            .get_by_id(fact.table)
            .map(|s| s.canonical_name.clone())
            .unwrap_or_else(|| format!("table#{}", fact.table.0));
        *budget -= 1;
        match inspection.row_by_id(fact.table, fact.row_id) {
            Some(row) => lines.push(format!(
                "{pad}  via {name} {{{}}}",
                row.iter().map(render_value).collect::<Vec<_>>().join(", ")
            )),
            None => lines.push(format!("{pad}  via {name} row#{}", fact.row_id)),
        }
        if let Some(sub) = inspection.trace(fact.table, fact.row_id as usize) {
            render_trace_body(inspection, &sub, lines, indent + 5, budget);
        }
    }
}

// ------------------------------------------------------------------ stats

fn stats_cli(raw: &[String]) -> Result<String> {
    let args = Args::parse(raw, &["explain-plan"])?;
    let file = args
        .positionals
        .first()
        .ok_or_else(|| Error::plain("usage: cinch meta stats [--explain-plan <rule>] <file.cinch>"))?;
    let inspection = load_inspection(Path::new(file))?;
    if let Some(rule) = args.value("explain-plan") {
        return render_rule_plan(&inspection, rule);
    }
    Ok(render_stats(&inspection))
}

fn render_stats(inspection: &MetaInspection) -> String {
    let mut lines = Vec::new();
    let stats_rows = inspection
        .tables
        .get("meta/rule-stats")
        .cloned()
        .unwrap_or_default();
    lines.push(format!(
        "Strata ({}), rules ({}), stats rows ({})",
        inspection.strata.len(),
        inspection.rules.len(),
        stats_rows.len()
    ));
    for stratum in &inspection.strata {
        let mut iters = 0u128;
        let mut emitted = 0u128;
        let mut elapsed = 0u128;
        let mut per_rule = Vec::new();
        for &rid in &stratum.rules {
            let Some(rule) = inspection.rules.iter().find(|r| r.id == rid) else {
                continue;
            };
            let symbol = crate::meta_tables::qualified_meta_symbol(&rule.module, &rule.name);
            let stat = stats_rows.iter().find(|row| {
                row.first().and_then(|v| v.as_str_like()) == Some(symbol.as_str())
                    && row.get(1).and_then(nat_of) == Some(stratum.id.0 as u128)
            });
            let (r_iters, r_emitted, r_elapsed) = match stat {
                Some(row) => (
                    row.get(2).and_then(nat_of).unwrap_or(0),
                    row.get(3).and_then(nat_of).unwrap_or(0),
                    row.get(4).and_then(nat_of).unwrap_or(0),
                ),
                None => (0, 0, 0),
            };
            iters = iters.max(r_iters);
            emitted += r_emitted;
            elapsed += r_elapsed;
            per_rule.push((symbol, r_iters, r_emitted, r_elapsed));
        }
        lines.push(format!(
            "stratum {} [{}] tables={} rules={} iters={} rows={} elapsed={}us",
            stratum.id.0,
            if stratum.is_recursive {
                "recursive"
            } else {
                "single-pass"
            },
            stratum
                .tables
                .iter()
                .filter_map(|t| inspection.registry.get_by_id(*t))
                .map(|s| s.canonical_name.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            stratum.rules.len(),
            iters,
            emitted,
            elapsed
        ));
        for (symbol, r_iters, r_emitted, r_elapsed) in per_rule {
            lines.push(format!(
                "  {symbol}: iters={r_iters} rows={r_emitted} elapsed={r_elapsed}us"
            ));
        }
    }
    let mut populated: Vec<(String, usize)> = inspection
        .tables
        .iter()
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(name, rows)| (name.clone(), rows.len()))
        .collect();
    populated.sort();
    lines.push(format!("Populated tables ({}):", populated.len()));
    for (name, count) in populated {
        lines.push(format!("  {name}={count}"));
    }
    lines.join("\n")
}

fn nat_of(value: &MetaValue) -> Option<u128> {
    match value {
        MetaValue::Nat(n) => Some(*n),
        MetaValue::Int(i) if *i >= 0 => Some(*i as u128),
        _ => None,
    }
}

fn render_rule_plan(inspection: &MetaInspection, rule_name: &str) -> Result<String> {
    let rule = inspection
        .rules
        .iter()
        .find(|r| format!("{}.{}", r.module, r.name) == rule_name || r.name == rule_name)
        .ok_or_else(|| {
            let mut known: Vec<String> = inspection
                .rules
                .iter()
                .map(|r| format!("{}.{}", r.module, r.name))
                .collect();
            known.sort();
            Error::plain(format!(
                "unknown meta rule `{rule_name}`; known rules: {}",
                if known.is_empty() {
                    "none".to_string()
                } else {
                    known.join(", ")
                }
            ))
        })?;
    let names = |ids: &[TableId]| {
        ids.iter()
            .filter_map(|t| inspection.registry.get_by_id(*t))
            .map(|s| s.canonical_name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let read_ids: Vec<TableId> = rule.reads.iter().map(|(t, ..)| *t).collect();
    let write_ids: Vec<TableId> = rule.writes.iter().map(|(t, _)| *t).collect();
    let mut lines = vec![format!(
        "rule {}.{} ({} -> {})",
        rule.module,
        rule.name,
        names(&read_ids),
        names(&write_ids)
    )];
    render_plan_lines(&rule.plan, &inspection.registry, &rule.var_names, 2, &mut lines);
    Ok(lines.join("\n"))
}

/// Access path and join order for one `RelPlan`, indented by nesting depth.
#[crate::grows_stack]
fn render_plan_lines(
    plan: &RelPlan,
    registry: &TableRegistry,
    vars: &HashMap<VarId, String>,
    indent: usize,
    lines: &mut Vec<String>,
) {
    let pad = " ".repeat(indent);
    let name_of = |id: TableId| {
        registry
            .get_by_id(id)
            .map(|s| s.canonical_name.clone())
            .unwrap_or_else(|| format!("table#{}", id.0))
    };
    let label = |bind: &VarId| match vars.get(bind) {
        Some(name) if !name.is_empty() => format!(" [{name}]"),
        _ => String::new(),
    };
    match plan {
        RelPlan::Empty => lines.push(format!("{pad}empty")),
        RelPlan::UnitRow => lines.push(format!("{pad}unit-row")),
        RelPlan::Scan {
            table,
            bind,
            filters,
            ..
        } => lines.push(format!(
            "{pad}scan {}{}{}",
            name_of(*table),
            label(bind),
            if filters.is_empty() {
                String::new()
            } else {
                format!(" ({} pushed filter(s))", filters.len())
            }
        )),
        RelPlan::LatticeProbe { table, bind, .. } => {
            lines.push(format!("{pad}lattice-probe {}{}", name_of(*table), label(bind)))
        }
        RelPlan::HashJoin {
            left,
            right_table,
            right_filters,
            ..
        } => {
            lines.push(format!(
                "{pad}hash-join {}{}",
                name_of(*right_table),
                if right_filters.is_empty() {
                    String::new()
                } else {
                    format!(" ({} filter(s))", right_filters.len())
                }
            ));
            render_plan_lines(left, registry, vars, indent + 2, lines);
        }
        RelPlan::CrossJoin { left, right } => {
            lines.push(format!("{pad}cross-join (cartesian)"));
            render_plan_lines(left, registry, vars, indent + 2, lines);
            render_plan_lines(right, registry, vars, indent + 2, lines);
        }
        RelPlan::WcojJoin {
            relations,
            join_vars,
        } => lines.push(format!(
            "{pad}wcoj-join [{}] over {} shared var(s)",
            relations
                .iter()
                .map(|a| name_of(a.table))
                .collect::<Vec<_>>()
                .join(", "),
            join_vars.len()
        )),
        RelPlan::Filter { input, .. } => {
            lines.push(format!("{pad}filter"));
            render_plan_lines(input, registry, vars, indent + 2, lines);
        }
        RelPlan::Let { input, bind, .. } => {
            lines.push(format!("{pad}let{}", label(bind)));
            render_plan_lines(input, registry, vars, indent + 2, lines);
        }
        RelPlan::FlatMap { input, bind, .. } => {
            lines.push(format!("{pad}flat-map{}", label(bind)));
            render_plan_lines(input, registry, vars, indent + 2, lines);
        }
        RelPlan::Reach {
            reflexive,
            edge_plan,
            ..
        } => {
            lines.push(format!("{pad}reach{}", if *reflexive { "*" } else { "+" }));
            render_plan_lines(edge_plan, registry, vars, indent + 2, lines);
        }
        RelPlan::SemiJoin { input, subplan } => {
            lines.push(format!("{pad}semi-join"));
            render_plan_lines(input, registry, vars, indent + 2, lines);
            render_plan_lines(subplan, registry, vars, indent + 2, lines);
        }
        RelPlan::AntiJoin {
            input, subplan, ..
        } => {
            lines.push(format!("{pad}anti-join"));
            render_plan_lines(input, registry, vars, indent + 2, lines);
            render_plan_lines(subplan, registry, vars, indent + 2, lines);
        }
        RelPlan::GroupBy { input, bind_key, .. } => {
            lines.push(format!("{pad}group-by{}", label(bind_key)));
            render_plan_lines(input, registry, vars, indent + 2, lines);
        }
        RelPlan::SortBy {
            input, bind_list, ..
        } => {
            lines.push(format!("{pad}sort-by{}", label(bind_list)));
            render_plan_lines(input, registry, vars, indent + 2, lines);
        }
        RelPlan::ToList { input, bind_list } => {
            lines.push(format!("{pad}to-list{}", label(bind_list)));
            render_plan_lines(input, registry, vars, indent + 2, lines);
        }
        RelPlan::ShortestWitness { table, .. } => {
            lines.push(format!("{pad}shortest-witness {}", name_of(*table)))
        }
        RelPlan::MaterializeRef { mat_id, .. } => {
            lines.push(format!("{pad}materialized#{mat_id}"))
        }
        RelPlan::EmitTable { input, target, .. } => {
            lines.push(format!("{pad}emit {}", name_of(*target)));
            render_plan_lines(input, registry, vars, indent + 2, lines);
        }
        RelPlan::JoinLattice { input, target, .. } => {
            lines.push(format!("{pad}join-cell {}", name_of(*target)));
            render_plan_lines(input, registry, vars, indent + 2, lines);
        }
    }
}

// ------------------------------------------------------------------ value rendering

/// Terminal rendering of one cell, in the surface literal syntax a `fact`
/// would accept where that syntax exists.
#[crate::grows_stack]
pub(crate) fn render_value(value: &MetaValue) -> String {
    match value {
        MetaValue::Unit => "()".into(),
        MetaValue::Bool(true) => "True".into(),
        MetaValue::Bool(false) => "False".into(),
        MetaValue::Int(i) => i.to_string(),
        MetaValue::Nat(n) => n.to_string(),
        MetaValue::Char(c) => format!("'{c}'"),
        MetaValue::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
        MetaValue::Bytes(bytes) => format!("bytes({})", bytes.len()),
        MetaValue::Symbol(s) => format!("'{s}"),
        MetaValue::ModulePath(s)
        | MetaValue::TypeId(s)
        | MetaValue::TypeExpr(s)
        | MetaValue::Scheme(s)
        | MetaValue::DeclAst(s)
        | MetaValue::ExprAst(s) => s.clone(),
        MetaValue::ExprPattern(s) => format!("lhs of '{s}"),
        MetaValue::ExprTemplate(s) => format!("rhs of '{s}"),
        MetaValue::Span(line, col) => format!("{line}:{col}"),
        MetaValue::ExpId(id)
        | MetaValue::CoreExprId(id)
        | MetaValue::CoreVarId(id)
        | MetaValue::CoreBlockId(id) => id.to_string(),
        MetaValue::Option(None) => "None".into(),
        MetaValue::Option(Some(inner)) => format!("Some {}", render_value(inner)),
        MetaValue::List(xs) => format!(
            "[{}]",
            xs.iter().map(render_value).collect::<Vec<_>>().join(", ")
        ),
        MetaValue::Set(xs) => format!(
            "{{{}}}",
            xs.iter().map(render_value).collect::<Vec<_>>().join(", ")
        ),
        MetaValue::Tuple(xs) => format!(
            "({})",
            xs.iter().map(render_value).collect::<Vec<_>>().join(", ")
        ),
        MetaValue::Map(entries) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(k, v)| format!("{} => {}", render_value(k), render_value(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        MetaValue::Record { fields } => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(n, v)| format!("{n} = {}", render_value(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        MetaValue::Adt { ctor, fields, .. } => {
            if fields.is_empty() {
                ctor.clone()
            } else {
                // A constructor applied to arguments is parenthesized
                // when it is itself an argument.
                let arg = |f: &MetaValue| match f {
                    MetaValue::Adt { fields, .. } if !fields.is_empty() => format!("({})", render_value(f)),
                    _ => render_value(f),
                };
                format!("{} {}", ctor, fields.iter().map(arg).collect::<Vec<_>>().join(" "))
            }
        }
        MetaValue::Bottom => "⊥".into(),
        MetaValue::Conflict(a, b) => {
            format!("conflict({}, {})", render_value(a), render_value(b))
        }
    }
}

/// Unused import guard: `ColumnSchema` is named by `parse_filters`'s
/// signature indirectly through `TableSchema::columns`.
#[allow(dead_code)]
fn _column_schema_is_public(_: &ColumnSchema) {}

// ------------------------------------------------------------------ diff

/// Tables whose rows carry wall-clock measurements rather than facts about
/// the program. They differ between two runs of the same source, so a
/// semantic diff skips them.
const DIFF_TIMING_TABLES: [&str; 2] = ["meta/rule-stats", "meta/compile-stats"];

fn diff_cli(raw: &[String]) -> Result<String> {
    let args = Args::parse(raw, &[])?;
    let pos = &args.positionals;
    match pos.len() {
        // Two `.cpk` artifacts: the artifact diff `cinch meta diff` has
        // always answered.
        2 if pos[0].ends_with(".cpk") && pos[1].ends_with(".cpk") => {
            driver::run_meta_diff(Path::new(&pos[0]), Path::new(&pos[1]))
        }
        // `<base>..<head> <file>`: check the same source at two revisions.
        2 => {
            let (base, head) = split_ref_range(&pos[0])?;
            diff_revisions(&base, &head, Path::new(&pos[1]))
        }
        // The same thing written as three words.
        3 => diff_revisions(&pos[0], &pos[1], Path::new(&pos[2])),
        _ => Err(Error::plain(
            "usage: cinch meta diff <base>..<head> <file.cinch> | cinch meta diff <old.cpk> <new.cpk>",
        )),
    }
}

/// Split `base..head` into its two revisions.
fn split_ref_range(spec: &str) -> Result<(String, String)> {
    let Some((base, head)) = spec.split_once("..") else {
        return Err(Error::plain(format!(
            "`{spec}` is not a revision range; write it as `<base>..<head>`"
        )));
    };
    if base.is_empty() || head.is_empty() || head.starts_with('.') {
        return Err(Error::plain(format!(
            "`{spec}` needs a revision on both sides of `..`"
        )));
    }
    Ok((base.to_string(), head.to_string()))
}

/// Check `file` as it exists at `base` and at `head`, then diff the two
/// converged fixed points.
fn diff_revisions(base: &str, head: &str, file: &Path) -> Result<String> {
    let repo = git_root()?;
    let rel = repo_relative(&repo, file)?;
    let mut old_tree = RevisionTree::materialize(&repo, base)?;
    let mut new_tree = RevisionTree::materialize(&repo, head)?;
    let old_inspection = load_inspection(&old_tree.path.join(&rel))?;
    let new_inspection = load_inspection(&new_tree.path.join(&rel))?;
    old_tree.remove(&repo);
    new_tree.remove(&repo);
    Ok(diff_inspections(&old_inspection, &new_inspection))
}

/// `file`'s path inside `repo`.
///
/// The argument may be relative to the working directory and may name a file
/// that only exists at one of the two revisions, so the file itself is never
/// canonicalized: its parent directory is, because that is what exists.
fn repo_relative(repo: &Path, file: &Path) -> Result<std::path::PathBuf> {
    let absolute = if file.is_absolute() {
        file.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| Error::plain(format!("current directory: {e}")))?
            .join(file)
    };
    let resolved = match (absolute.parent(), absolute.file_name()) {
        (Some(parent), Some(name)) => parent
            .canonicalize()
            .map(|p| p.join(name))
            .unwrap_or_else(|_| absolute.clone()),
        _ => absolute.clone(),
    };
    let repo = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    resolved
        .strip_prefix(&repo)
        .map(Path::to_path_buf)
        .map_err(|_| {
            Error::plain(format!(
                "{}: not inside the git repository at {}",
                file.display(),
                repo.display()
            ))
        })
}

/// The repository root of the working directory.
fn git_root() -> Result<std::path::PathBuf> {
    let out = git_output(None, &["rev-parse", "--show-toplevel"])?;
    Ok(std::path::PathBuf::from(out.trim()))
}

/// Run one git command, returning stdout.
fn git_output(dir: Option<&Path>, args: &[&str]) -> Result<String> {
    let mut cmd = std::process::Command::new("git");
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    let out = cmd
        .args(args)
        .output()
        .map_err(|e| Error::plain(format!("git {}: {e}", args.join(" "))))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(Error::plain(format!(
            "git {}: {}",
            args.join(" "),
            stderr.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// One revision's tree, checked out detached into a scratch directory.
///
/// `git worktree add --detach` gives the whole project (manifest, imports,
/// sibling modules) at that revision, which is what checking the file there
/// needs. The worktree is removed on drop.
struct RevisionTree {
    path: std::path::PathBuf,
}

impl RevisionTree {
    fn materialize(repo: &Path, rev: &str) -> Result<RevisionTree> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "cinch-meta-diff-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        git_output(
            Some(repo),
            &[
                "worktree",
                "add",
                "--detach",
                "--force",
                &path.to_string_lossy(),
                rev,
            ],
        )?;
        Ok(RevisionTree { path })
    }

    fn remove(&mut self, repo: &Path) {
        let _ = git_output(
            Some(repo),
            &[
                "worktree",
                "remove",
                "--force",
                &self.path.to_string_lossy(),
            ],
        );
        if self.path.exists() {
            let _ = std::fs::remove_dir_all(&self.path);
            let _ = git_output(Some(repo), &["worktree", "prune"]);
        }
    }
}

impl Drop for RevisionTree {
    fn drop(&mut self) {
        // `remove` normally runs first and takes the repository with it; a
        // path that survives an error still must not leak a checkout.
        if self.path.exists() {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// The semantic table diff of two fixed points.
///
/// A row's identity is its non-positional content: inserting a line above a
/// declaration shifts every span in the file, and that is not a semantic
/// change. Rows are therefore keyed by their columns with `Span` columns
/// elided, and printed in full, so a moved declaration disappears from the
/// diff while a new route still shows where it lives.
fn diff_inspections(old: &MetaInspection, new: &MetaInspection) -> String {
    let mut names: Vec<&String> = old
        .tables
        .keys()
        .chain(new.tables.keys())
        .filter(|n| !DIFF_TIMING_TABLES.contains(&n.as_str()))
        .collect();
    names.sort();
    names.dedup();
    let mut added: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    for name in names {
        let old_rows = row_texts(old, name);
        let new_rows = row_texts(new, name);
        for (identity, rendered) in &new_rows {
            if !old_rows.contains_key(identity) {
                added.push(format!("+ {name}: {rendered}"));
            }
        }
        for (identity, rendered) in &old_rows {
            if !new_rows.contains_key(identity) {
                removed.push(format!("- {name}: {rendered}"));
            }
        }
    }
    if added.is_empty() && removed.is_empty() {
        return "no table differences".to_string();
    }
    // Rows are already sorted by table; a table's additions and removals
    // interleave only when a cell changed, and the two blocks read better
    // than a line-by-line interleave.
    let mut lines = added;
    lines.extend(removed);
    lines.join("\n")
}

/// One table's rows as an identity map: the identity is the row without its
/// span columns, the value is the whole row rendered.
fn row_texts(
    inspection: &MetaInspection,
    table: &str,
) -> std::collections::BTreeMap<String, String> {
    let Some(rows) = inspection.tables.get(table) else {
        return Default::default();
    };
    let positional: Vec<bool> = inspection
        .registry
        .lookup(table)
        .map(|schema| {
            schema
                .columns
                .iter()
                .map(|c| matches!(c.col_type, crate::meta_tables::MetaColType::Span))
                .collect()
        })
        .unwrap_or_default();
    let mut out = std::collections::BTreeMap::new();
    for row in rows {
        let render = |keep_span: bool| {
            row.iter()
                .enumerate()
                .filter(|(i, _)| keep_span || !positional.get(*i).copied().unwrap_or(false))
                .map(|(_, v)| render_value(v))
                .collect::<Vec<_>>()
                .join(", ")
        };
        // Two rows with the same non-positional content are the same fact;
        // the first rendering is as good as any.
        out.entry(render(false)).or_insert_with(|| render(true));
    }
    out
}
