// ============ TLA+-like Explicit-State Machines, Bounded Model Checker, and Stuttering Refinement ============
//
// Prototype vertical slice integrating:
// - Explicit-state coalgebras (`machine Name where { state = S; init = e; actions = [...]; ... }`)
// - Stuttering-invariant temporal contracts (`always`, `deadlock_free`, `eventually`, `leads_to`, `recur`, `stable`)
// - Type-directed finite domain enumeration (`Bool`, finite ADT enums, refined `InRange`/`Fin` integers)
// - Automatic sound symmetry reduction (verified via absence of `Ord` on symmetric nominal types)
// - Static field-footprint Partial Order Reduction (POR)
// - Tarjan SCC + Emerson-Lei fair-SCC lasso counterexample finder (`WF` and `SF`)
// - Checked stuttering-aware simulation refinement (`refines Concrete Abstract where { view = f; [measure = r] }`)

/// Canonical hashable/comparable structural key for a compile-time `Value`.
#[derive(crate::StackClone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum StateKey {
    Word(i64),
    Big { nat: bool, digits: String },
    Bool(bool),
    Unit,
    Sym(String),
    Name(String),
    Str(String),
    Adt { ctor: String, tag: usize, fields: Vec<StateKey> },
    Bytes(Vec<u8>),
}

impl StateKey {
    #[crate::grows_stack]
    fn from_value(v: &Value) -> Result<Self> {
        match v {
            Value::Word(w) => Ok(StateKey::Word(*w)),
            Value::Big { nat, digits } => Ok(StateKey::Big {
                nat: *nat,
                digits: digits.clone(),
            }),
            Value::Bool(b) => Ok(StateKey::Bool(*b)),
            Value::Unit => Ok(StateKey::Unit),
            Value::Sym(s) => Ok(StateKey::Sym(s.clone())),
            Value::Name(s) => Ok(StateKey::Name(s.clone())),
            Value::Str(s) => Ok(StateKey::Str(s.clone())),
            Value::Bytes(b) => Ok(StateKey::Bytes(b.borrow().clone())),
            Value::Adt { ctor, tag, fields } => {
                let mut out = Vec::with_capacity(fields.len());
                for f in fields {
                    out.push(StateKey::from_value(f)?);
                }
                Ok(StateKey::Adt {
                    ctor: ctor.clone(),
                    tag: *tag,
                    fields: out,
                })
            }
            other => Err(Error::plain(format!(
                "temporal model checker: state value `{}` is not inspectable/hashable data (use explicit-state coalgebra records rather than opaque closures)",
                value_kind_name(other)
            ))),
        }
    }

    /// First-appearance symmetry canonicalization over symmetric ADT constructor families.
    /// When a type `T` has no `Ord` instance (verified against `Checker::instance_list`),
    /// permuting its nullary constructors or wrapped token values preserves all symmetric
    /// temporal properties.
    fn canonicalize_symmetry(&self, sym_ctors: &HashMap<String, Vec<String>>) -> Self {
        if sym_ctors.is_empty() {
            return self.clone();
        }
        let mut maps: HashMap<String, HashMap<StateKey, StateKey>> = HashMap::new();
        self.canon_rec(sym_ctors, &mut maps)
    }

    #[crate::grows_stack]
    fn canon_rec(
        &self,
        sym_ctors: &HashMap<String, Vec<String>>,
        maps: &mut HashMap<String, HashMap<StateKey, StateKey>>,
    ) -> Self {
        match self {
            StateKey::Adt { ctor, tag, fields } => {
                // Check if this constructor belongs to a declared symmetric type family.
                for (family, members) in sym_ctors {
                    if members.iter().any(|m| m == ctor) {
                        if fields.is_empty() {
                            // Nullary enum constructor of a symmetric type (e.g. `NodeA | NodeB`).
                            let entry = maps.entry(family.clone()).or_default();
                            if let Some(mapped) = entry.get(self) {
                                return mapped.clone();
                            }
                            let idx = entry.len();
                            let target_ctor = members.get(idx).cloned().unwrap_or_else(|| ctor.clone());
                            let mapped = StateKey::Adt {
                                ctor: target_ctor,
                                tag: idx,
                                fields: Vec::new(),
                            };
                            entry.insert(self.clone(), mapped.clone());
                            return mapped;
                        } else if fields.len() == 1 {
                            // Single-field nominal wrapper (e.g. `data JobId = JobId Nat`).
                            let entry = maps.entry(family.clone()).or_default();
                            if let Some(mapped) = entry.get(self) {
                                return mapped.clone();
                            }
                            let idx = entry.len() as i64;
                            let mapped_field = match &fields[0] {
                                StateKey::Big { nat, .. } => StateKey::Big {
                                    nat: *nat,
                                    digits: idx.to_string(),
                                },
                                _ => StateKey::Word(idx),
                            };
                            let mapped = StateKey::Adt {
                                ctor: ctor.clone(),
                                tag: *tag,
                                fields: vec![mapped_field],
                            };
                            entry.insert(self.clone(), mapped.clone());
                            return mapped;
                        }
                    }
                }
                StateKey::Adt {
                    ctor: ctor.clone(),
                    tag: *tag,
                    fields: fields.iter().map(|f| f.canon_rec(sym_ctors, maps)).collect(),
                }
            }
            other => other.clone(),
        }
    }
}

/// Human-readable Cinch rendering of a `Value` for counterexample traces.
#[crate::grows_stack]
fn format_mc_value(v: &Value, record_fields: &HashMap<String, Vec<String>>) -> String {
    match v {
        Value::Word(w) => w.to_string(),
        Value::Big { digits, .. } => digits.clone(),
        Value::Bool(b) => if *b { "True".into() } else { "False".into() },
        Value::Unit => "()".into(),
        Value::Sym(s) => format!("'{s}"),
        Value::Name(s) => format!("`{s}"),
        Value::Str(s) => format!("{s:?}"),
        Value::Bytes(b) => format!("Bytes({} bytes)", b.borrow().len()),
        Value::Adt { ctor, tag, fields } => {
            let short = ctor.rsplit('.').next().unwrap_or(ctor);
            if short == "Nil" && fields.is_empty() {
                return "[]".into();
            }
            if short == "Cons" && fields.len() == 2 {
                let mut items = Vec::new();
                let mut cur = v;
                let mut ok = true;
                while let Value::Adt { ctor: c, tag: t, fields: fs } = cur {
                    let cs = c.rsplit('.').next().unwrap_or(c);
                    if (*t == 0 || cs == "Nil") && fs.is_empty() {
                        break;
                    } else if (*t == 1 || cs == "Cons") && fs.len() == 2 {
                        items.push(format_mc_value(&fs[0], record_fields));
                        cur = &fs[1];
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    return format!("[{}]", items.join(", "));
                }
            }
            if let Some(names) = record_fields.get(ctor).or_else(|| record_fields.get(short)) {
                if names.len() == fields.len() && !names.is_empty() {
                    let parts: Vec<String> = names
                        .iter()
                        .zip(fields)
                        .map(|(n, f)| format!("{n} = {}", format_mc_value(f, record_fields)))
                        .collect();
                    return format!("{short} {{ {} }}", parts.join(", "));
                }
            }
            if fields.is_empty() {
                if short.is_empty() {
                    format!("#{tag}")
                } else {
                    short.to_string()
                }
            } else {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|f| format_mc_value(f, record_fields))
                    .collect();
                format!("({short} {})", parts.join(" "))
            }
        }
        other => format!("<{}>", value_kind_name(other)),
    }
}

/// Compute a concise field-by-field diff when both values are records of the same type.
fn format_state_diff(
    prev: &Value,
    next: &Value,
    record_fields: &HashMap<String, Vec<String>>,
) -> Option<String> {
    if let (
        Value::Adt { ctor: c1, fields: f1, .. },
        Value::Adt { ctor: c2, fields: f2, .. },
    ) = (prev, next)
    {
        if c1 == c2 && f1.len() == f2.len() {
            let short = c1.rsplit('.').next().unwrap_or(c1);
            if let Some(names) = record_fields.get(c1).or_else(|| record_fields.get(short)) {
                if names.len() == f1.len() && !names.is_empty() {
                    let mut diffs = Vec::new();
                    for ((n, v1), v2) in names.iter().zip(f1).zip(f2) {
                        let s1 = format_mc_value(v1, record_fields);
                        let s2 = format_mc_value(v2, record_fields);
                        if s1 != s2 {
                            diffs.push(format!("{n}: {s1} -> {s2}"));
                        }
                    }
                    if diffs.is_empty() {
                        return Some("(no fields changed)".into());
                    }
                    return Some(format!("(changed: {})", diffs.join(", ")));
                }
            }
        }
    }
    None
}

/// Summary of one action on an explored state machine (for CLI, REPL, and LSP).
#[derive(Clone, Debug)]
#[derive(crate::Snap)]
pub struct MachineActionReport {
    pub name: String,
    pub fn_id: String,
    pub read_fields: Vec<String>,
    pub write_fields: Vec<String>,
    pub result_kind: String,
    pub param_domains: Vec<Vec<String>>,
    pub fair: bool,
    pub strong_fair: bool,
    pub fair_each: bool,
    pub strong_fair_each: bool,
}

/// Summary of one temporal contract evaluated on an explored state machine.
#[derive(Clone, Debug)]
#[derive(crate::Snap)]
pub struct MachineContractReport {
    pub name: String,
    pub kind: String,
    pub formula: String,
    pub assumptions: Vec<String>,
    pub passed: bool,
    pub detail: String,
    pub span: ast::Span,
}

/// Summary of one `refines` declaration evaluated on an explored state machine.
#[derive(Clone, Debug)]
#[derive(crate::Snap)]
pub struct MachineRefinesReport {
    pub concrete: String,
    pub abstract_target: String,
    pub has_measure: bool,
    pub passed: bool,
    pub detail: String,
    pub span: ast::Span,
}

/// Full inspection snapshot of an explored `machine` declaration, retained for
/// CLI (`cinch model`), REPL (`:machines`/`:machine`/`:explore`/`:trace`/`:dot`),
/// and LSP hover/diagnostics.
#[derive(Clone, Debug)]
#[derive(crate::Snap)]
pub struct MachineReport {
    pub module: String,
    pub name: String,
    pub span: ast::Span,
    pub state_type: String,
    pub max_states: usize,
    pub capped: bool,
    pub states: Vec<String>,
    pub edges: Vec<Vec<(String, usize)>>,
    pub edge_diffs: Vec<Vec<Option<String>>>,
    pub parent: Vec<Option<(usize, String)>>,
    pub diameter: usize,
    pub deadlocks: Vec<usize>,
    pub actions: Vec<MachineActionReport>,
    pub fair: Vec<String>,
    pub strong_fair: Vec<String>,
    pub fair_each: Vec<String>,
    pub strong_fair_each: Vec<String>,
    pub symmetry_types: Vec<String>,
    pub symmetry_merged: usize,
    pub por_independent_pairs: Vec<(String, String)>,
    pub contracts: Vec<MachineContractReport>,
    pub refinements: Vec<MachineRefinesReport>,
}

impl MachineReport {
    pub fn edge_count(&self) -> usize {
        self.edges.iter().map(|e| e.len()).sum()
    }

    pub fn format_trace_to(&self, target: usize) -> Option<String> {
        if target >= self.states.len() {
            return None;
        }
        let mut chain = Vec::new();
        let mut cur = target;
        while let Some((prev, label)) = &self.parent[cur] {
            chain.push((*prev, label.clone(), cur));
            cur = *prev;
        }
        chain.reverse();
        let mut lines = vec![format!("  State 0 (init): {}", self.states[0])];
        for (step, (prev_idx, label, s_idx)) in chain.into_iter().enumerate() {
            let diff = self
                .edges
                .get(prev_idx)
                .and_then(|es| es.iter().position(|(l, dst)| l == &label && *dst == s_idx))
                .and_then(|pos| self.edge_diffs.get(prev_idx).and_then(|ds| ds.get(pos)))
                .and_then(|d| d.as_deref());
            match diff {
                Some(d) => lines.push(format!("  --[{label}]-->  {d}")),
                None => lines.push(format!("  --[{label}]-->")),
            }
            lines.push(format!("  State {} (#{s_idx}): {}", step + 1, self.states[s_idx]));
        }
        Some(lines.join("\n"))
    }

    pub fn format_state(&self, idx: usize) -> Option<String> {
        let state_str = self.states.get(idx)?;
        let mut lines = Vec::new();
        let tag = if idx == 0 { " (init)" } else { "" };
        lines.push(format!("State #{idx}{tag}: {state_str}"));
        let es = &self.edges[idx];
        if es.is_empty() {
            lines.push("  (deadlock: no enabled actions)".to_string());
        } else {
            lines.push(format!("  enabled transitions ({}):", es.len()));
            for (pos, (lbl, dst)) in es.iter().enumerate() {
                let diff = self
                    .edge_diffs
                    .get(idx)
                    .and_then(|ds| ds.get(pos))
                    .and_then(|d| d.as_deref());
                match diff {
                    Some(d) => lines.push(format!("    --[{lbl}]--> #{dst}: {}  {d}", self.states[*dst])),
                    None => lines.push(format!("    --[{lbl}]--> #{dst}: {}", self.states[*dst])),
                }
            }
        }
        Some(lines.join("\n"))
    }

    pub fn format_summary(&self) -> String {
        let mut out = Vec::new();
        let cap_note = if self.capped {
            format!(" [CAPPED at max_states={}]", self.max_states)
        } else {
            String::new()
        };
        out.push(format!(
            "machine {}.{} (state :: {}){cap_note}",
            self.module, self.name, self.state_type
        ));
        out.push(format!(
            "  explored: {} state(s), {} transition(s), max depth {}, {} deadlock(s)",
            self.states.len(),
            self.edge_count(),
            self.diameter,
            self.deadlocks.len()
        ));
        if !self.symmetry_types.is_empty() {
            out.push(format!(
                "  symmetry: [{}] ({} symmetric state(s) merged)",
                self.symmetry_types.join(", "),
                self.symmetry_merged
            ));
        }
        if !self.por_independent_pairs.is_empty() {
            let pairs: Vec<String> = self
                .por_independent_pairs
                .iter()
                .map(|(a, b)| format!("{a} || {b}"))
                .collect();
            out.push(format!(
                "  POR independent pairs ({}): {}",
                pairs.len(),
                pairs.join(", ")
            ));
        }
        out.push(format!("  init: {}", self.states.first().cloned().unwrap_or_default()));
        out.push("  actions:".to_string());
        for a in &self.actions {
            let mut tags = Vec::new();
            if a.strong_fair {
                tags.push("strong_fair");
            } else if a.fair {
                tags.push("fair");
            }
            if a.strong_fair_each {
                tags.push("strong_fair_each");
            } else if a.fair_each {
                tags.push("fair_each");
            }
            let fair_tag = if tags.is_empty() {
                String::new()
            } else {
                format!(" [{}]", tags.join(", "))
            };
            if a.param_domains.is_empty() {
                out.push(format!("    - {} ({}){fair_tag}", a.name, a.result_kind));
            } else {
                let doms: Vec<String> = a
                    .param_domains
                    .iter()
                    .map(|d| format!("[{}]", d.join(", ")))
                    .collect();
                out.push(format!(
                    "    - {} ({}) params: {}{fair_tag}",
                    a.name,
                    a.result_kind,
                    doms.join(" x ")
                ));
            }
        }
        if !self.deadlocks.is_empty() {
            let ids: Vec<String> = self.deadlocks.iter().take(5).map(|i| format!("#{i}")).collect();
            out.push(format!("  deadlock states: {}", ids.join(", ")));
        }
        if !self.contracts.is_empty() {
            out.push("  contracts:".to_string());
            for c in &self.contracts {
                let status = if c.passed { "PASS" } else { "FAIL" };
                let assm = if c.assumptions.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", c.assumptions.join("; "))
                };
                out.push(format!("    - [{status}] {} {} ({}){assm}", c.kind, c.name, c.formula));
                if !c.passed {
                    for line in c.detail.lines() {
                        out.push(format!("      {line}"));
                    }
                }
            }
        }
        if !self.refinements.is_empty() {
            out.push("  refinements:".to_string());
            for r in &self.refinements {
                let status = if r.passed { "PASS" } else { "FAIL" };
                let m = if r.has_measure { " (with measure)" } else { "" };
                out.push(format!("    - [{status}] refines {} {}{m}", r.concrete, r.abstract_target));
                if !r.passed {
                    for line in r.detail.lines() {
                        out.push(format!("      {line}"));
                    }
                }
            }
        }
        out.join("\n")
    }

    pub fn format_hover_markdown(&self) -> String {
        let mut lines = Vec::new();
        lines.push(format!("```cinch\nmachine {} where\n  state = {}\n```", self.name, self.state_type));
        let cap = if self.capped {
            format!(" (**capped** at `max_states = {}`)", self.max_states)
        } else {
            String::new()
        };
        lines.push(format!(
            "- **Explored:** {} states, {} transitions, depth {}{cap}",
            self.states.len(),
            self.edge_count(),
            self.diameter
        ));
        if !self.symmetry_types.is_empty() || !self.por_independent_pairs.is_empty() {
            lines.push(format!(
                "- **Reductions:** {} symmetry-merged, {} POR independent pair(s)",
                self.symmetry_merged,
                self.por_independent_pairs.len()
            ));
        }
        if self.deadlocks.is_empty() {
            lines.push("- **Deadlocks:** none".to_string());
        } else {
            lines.push(format!("- **Deadlocks:** {} state(s) (first: `#{}`)", self.deadlocks.len(), self.deadlocks[0]));
        }
        if !self.contracts.is_empty() {
            lines.push("\n**Contracts**".to_string());
            for c in &self.contracts {
                let icon = if c.passed { "✓" } else { "✗" };
                lines.push(format!("- {icon} `{}` (`{}`): `{}`", c.name, c.kind, c.formula));
            }
        }
        if !self.refinements.is_empty() {
            lines.push("\n**Refinements**".to_string());
            for r in &self.refinements {
                let icon = if r.passed { "✓" } else { "✗" };
                lines.push(format!("- {icon} `refines {} {}`", r.concrete, r.abstract_target));
            }
        }
        lines.join("\n")
    }

    pub fn to_dot(&self) -> String {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let mut out = Vec::new();
        out.push(format!("digraph \"{}\" {{", esc(&self.name)));
        out.push("  rankdir=LR;".to_string());
        out.push("  node [shape=box, fontname=\"monospace\"];".to_string());
        for (i, st) in self.states.iter().enumerate() {
            let is_dead = self.edges[i].is_empty();
            let style = if i == 0 && is_dead {
                ", style=\"bold,filled\", fillcolor=\"#ffd6d6\""
            } else if i == 0 {
                ", style=\"bold,filled\", fillcolor=\"#e8f5e9\""
            } else if is_dead {
                ", style=\"filled\", fillcolor=\"#ffd6d6\""
            } else {
                ""
            };
            let prefix = if i == 0 { "init: " } else { "" };
            out.push(format!("  s{i} [label=\"#{i} {prefix}{}\"{style}];", esc(st)));
        }
        for (u, es) in self.edges.iter().enumerate() {
            for (lbl, v) in es {
                out.push(format!("  s{u} -> s{v} [label=\"{}\"];", esc(lbl)));
            }
        }
        out.push("}".to_string());
        out.join("\n")
    }

    pub fn to_json(&self) -> String {
        use crate::lsp::Json;
        let actions: Vec<Json> = self
            .actions
            .iter()
            .map(|a| {
                Json::obj(vec![
                    ("name", Json::Str(a.name.clone())),
                    ("result_kind", Json::Str(a.result_kind.clone())),
                    (
                        "param_domains",
                        Json::Arr(
                            a.param_domains
                                .iter()
                                .map(|d| Json::Arr(d.iter().map(|v| Json::Str(v.clone())).collect()))
                                .collect(),
                        ),
                    ),
                    ("fair", Json::Bool(a.fair)),
                    ("strong_fair", Json::Bool(a.strong_fair)),
                    ("fair_each", Json::Bool(a.fair_each)),
                    ("strong_fair_each", Json::Bool(a.strong_fair_each)),
                ])
            })
            .collect();
        let contracts: Vec<Json> = self
            .contracts
            .iter()
            .map(|c| {
                Json::obj(vec![
                    ("name", Json::Str(c.name.clone())),
                    ("kind", Json::Str(c.kind.clone())),
                    ("formula", Json::Str(c.formula.clone())),
                    (
                        "assumptions",
                        Json::Arr(c.assumptions.iter().map(|a| Json::Str(a.clone())).collect()),
                    ),
                    ("passed", Json::Bool(c.passed)),
                    ("detail", Json::Str(c.detail.clone())),
                ])
            })
            .collect();
        let refinements: Vec<Json> = self
            .refinements
            .iter()
            .map(|r| {
                Json::obj(vec![
                    ("concrete", Json::Str(r.concrete.clone())),
                    ("abstract", Json::Str(r.abstract_target.clone())),
                    ("has_measure", Json::Bool(r.has_measure)),
                    ("passed", Json::Bool(r.passed)),
                    ("detail", Json::Str(r.detail.clone())),
                ])
            })
            .collect();
        let por: Vec<Json> = self
            .por_independent_pairs
            .iter()
            .map(|(a, b)| Json::Arr(vec![Json::Str(a.clone()), Json::Str(b.clone())]))
            .collect();
        Json::obj(vec![
            ("module", Json::Str(self.module.clone())),
            ("name", Json::Str(self.name.clone())),
            ("state_type", Json::Str(self.state_type.clone())),
            ("max_states", Json::Num(self.max_states as f64)),
            ("capped", Json::Bool(self.capped)),
            ("state_count", Json::Num(self.states.len() as f64)),
            ("edge_count", Json::Num(self.edge_count() as f64)),
            ("diameter", Json::Num(self.diameter as f64)),
            (
                "deadlocks",
                Json::Arr(self.deadlocks.iter().map(|&d| Json::Num(d as f64)).collect()),
            ),
            ("symmetry_merged", Json::Num(self.symmetry_merged as f64)),
            (
                "symmetry_types",
                Json::Arr(self.symmetry_types.iter().map(|s| Json::Str(s.clone())).collect()),
            ),
            ("por_independent_pairs", Json::Arr(por)),
            (
                "fair",
                Json::Arr(self.fair.iter().map(|s| Json::Str(s.clone())).collect()),
            ),
            (
                "strong_fair",
                Json::Arr(self.strong_fair.iter().map(|s| Json::Str(s.clone())).collect()),
            ),
            (
                "fair_each",
                Json::Arr(self.fair_each.iter().map(|s| Json::Str(s.clone())).collect()),
            ),
            (
                "strong_fair_each",
                Json::Arr(self.strong_fair_each.iter().map(|s| Json::Str(s.clone())).collect()),
            ),
            ("actions", Json::Arr(actions)),
            ("contracts", Json::Arr(contracts)),
            ("refinements", Json::Arr(refinements)),
        ])
        .to_text()
    }
}

/// Static field-access footprint of a machine action over the state record
/// (used to compute action independence for Partial Order Reduction).
#[derive(Clone, Debug, Default)]
struct ActionFootprint {
    reads: HashSet<usize>,
    writes: HashSet<usize>,
    opaque: bool,
}

impl ActionFootprint {
    fn independent_of(&self, other: &ActionFootprint) -> bool {
        if self.opaque || other.opaque {
            return false;
        }
        let w1_hits_2 = self
            .writes
            .iter()
            .any(|f| other.reads.contains(f) || other.writes.contains(f));
        let w2_hits_1 = other
            .writes
            .iter()
            .any(|f| self.reads.contains(f) || self.writes.contains(f));
        !w1_hits_2 && !w2_hits_1
    }
}

#[derive(Clone, Debug)]
enum ActionResultKind {
    Direct,
    Option,
    List,
}

#[derive(Clone, Debug)]
struct CompiledAction {
    name: String,
    fn_id: GlobalId,
    /// Finite argument domains for parameterized actions (`P1 -> ... -> Pk -> State -> ...`).
    arg_domains: Vec<Vec<(String, Value)>>,
    result_kind: ActionResultKind,
    footprint: ActionFootprint,
}

struct ExploredMachine {
    module: String,
    name: String,
    span: ast::Span,
    state_ty: Ty,
    max_states: usize,
    init_val: Value,
    actions: Vec<CompiledAction>,
    fair: HashSet<usize>,
    strong_fair: HashSet<usize>,
    fair_each: HashSet<usize>,
    strong_fair_each: HashSet<usize>,
    sym_types: Vec<String>,
    sym_ctors: HashMap<String, Vec<String>>,
    /// Concrete representative `Value` for each explored state index (0 = init).
    states: Vec<Value>,
    /// Canonical key per state index.
    keys: Vec<StateKey>,
    /// Map from canonical key to state index.
    index: HashMap<StateKey, usize>,
    /// Full transition graph: `edges[u]` = list of `(action_idx, display_label, v)`.
    edges: Vec<Vec<(usize, String, usize)>>,
    /// Shortest-path BFS parent pointers for counterexample trace reconstruction.
    parent: Vec<Option<(usize, String)>>,
    /// Number of states deduplicated specifically by symmetry canonicalization.
    symmetry_merged: usize,
    /// Pairs of action names proven independent by static field-footprint analysis (POR).
    por_independent_pairs: Vec<(String, String)>,
    /// Number of transitions that POR could commute (reported in verification receipt).
    por_commuting_pairs: usize,
    /// Whether exploration hit `max_states`.
    capped: bool,
    /// Record field names for pretty-printing traces.
    record_fields: HashMap<String, Vec<String>>,
    /// Whether any liveness contract was declared on this machine.
    has_liveness: bool,
    /// Collected contract reports for CLI/REPL/LSP inspection.
    contract_reports: Vec<MachineContractReport>,
    /// Collected refinement reports for CLI/REPL/LSP inspection.
    refines_reports: Vec<MachineRefinesReport>,
}

impl ExploredMachine {
    fn trace_to(&self, target: usize) -> Vec<String> {
        let mut chain = Vec::new();
        let mut cur = target;
        while let Some((prev, label)) = &self.parent[cur] {
            chain.push((*prev, label.clone(), cur));
            cur = *prev;
        }
        chain.reverse();
        let mut lines = vec![format!(
            "  State 0 (init): {}",
            format_mc_value(&self.states[0], &self.record_fields)
        )];
        for (step, (prev_idx, label, s_idx)) in chain.into_iter().enumerate() {
            match format_state_diff(&self.states[prev_idx], &self.states[s_idx], &self.record_fields) {
                Some(diff) => lines.push(format!("  --[{label}]-->  {diff}")),
                None => lines.push(format!("  --[{label}]-->")),
            }
            lines.push(format!(
                "  State {}: {}",
                step + 1,
                format_mc_value(&self.states[s_idx], &self.record_fields)
            ));
        }
        lines
    }

    fn action_enabled_at(&self, s: usize, act: usize) -> bool {
        self.edges[s].iter().any(|(a, _, _)| *a == act)
    }

    fn instance_enabled_at(&self, s: usize, act: usize, label: &str) -> bool {
        self.edges[s]
            .iter()
            .any(|(a, lbl, _)| *a == act && lbl == label)
    }

    fn to_report(&self) -> MachineReport {
        let states: Vec<String> = self
            .states
            .iter()
            .map(|v| format_mc_value(v, &self.record_fields))
            .collect();
        let mut edges_out = Vec::with_capacity(self.edges.len());
        let mut edge_diffs = Vec::with_capacity(self.edges.len());
        let mut deadlocks = Vec::new();
        for (u, es) in self.edges.iter().enumerate() {
            if es.is_empty() {
                deadlocks.push(u);
            }
            let mut row = Vec::with_capacity(es.len());
            let mut drow = Vec::with_capacity(es.len());
            for (_, lbl, v) in es {
                row.push((lbl.clone(), *v));
                drow.push(format_state_diff(&self.states[u], &self.states[*v], &self.record_fields));
            }
            edges_out.push(row);
            edge_diffs.push(drow);
        }
        // BFS allocates parents before children (`prev < s`), so diameter is O(N).
        let mut depths = vec![0usize; self.states.len()];
        let mut diameter = 0usize;
        for s in 0..self.states.len() {
            if let Some((prev, _)) = &self.parent[s] {
                depths[s] = depths[*prev] + 1;
                diameter = diameter.max(depths[s]);
            }
        }
        let field_label = |idx: usize| -> String {
            self.record_fields
                .iter()
                .find_map(|(_, names)| names.get(idx).cloned())
                .unwrap_or_else(|| format!("slot_{idx}"))
        };
        let actions: Vec<MachineActionReport> = self
            .actions
            .iter()
            .enumerate()
            .map(|(idx, a)| {
                let mut rfields: Vec<String> = a.footprint.reads.iter().map(|&i| field_label(i)).collect();
                rfields.sort();
                rfields.dedup();
                let mut wfields: Vec<String> = a.footprint.writes.iter().map(|&i| field_label(i)).collect();
                wfields.sort();
                wfields.dedup();
                MachineActionReport {
                    name: a.name.clone(),
                    fn_id: a.fn_id.0.to_string(),
                    read_fields: rfields,
                    write_fields: wfields,
                    result_kind: match a.result_kind {
                        ActionResultKind::Direct => "State".into(),
                        ActionResultKind::Option => "Option State".into(),
                        ActionResultKind::List => "List State".into(),
                    },
                    param_domains: a
                        .arg_domains
                        .iter()
                        .map(|dom| dom.iter().map(|(s, _)| s.clone()).collect())
                        .collect(),
                    fair: self.fair.contains(&idx),
                    strong_fair: self.strong_fair.contains(&idx),
                    fair_each: self.fair_each.contains(&idx),
                    strong_fair_each: self.strong_fair_each.contains(&idx),
                }
            })
            .collect();
        let mut fair: Vec<String> = self.fair.iter().map(|&i| self.actions[i].name.clone()).collect();
        fair.sort();
        let mut strong_fair: Vec<String> =
            self.strong_fair.iter().map(|&i| self.actions[i].name.clone()).collect();
        strong_fair.sort();
        let mut fair_each: Vec<String> =
            self.fair_each.iter().map(|&i| self.actions[i].name.clone()).collect();
        fair_each.sort();
        let mut strong_fair_each: Vec<String> =
            self.strong_fair_each.iter().map(|&i| self.actions[i].name.clone()).collect();
        strong_fair_each.sort();
        MachineReport {
            module: self.module.clone(),
            name: self.name.clone(),
            span: self.span,
            state_type: format!("{}", self.state_ty),
            max_states: self.max_states,
            capped: self.capped,
            states,
            edges: edges_out,
            edge_diffs,
            parent: self.parent.clone(),
            diameter,
            deadlocks,
            actions,
            fair,
            strong_fair,
            fair_each,
            strong_fair_each,
            symmetry_types: self.sym_types.clone(),
            symmetry_merged: self.symmetry_merged,
            por_independent_pairs: self.por_independent_pairs.clone(),
            contracts: self.contract_reports.clone(),
            refinements: self.refines_reports.clone(),
        }
    }
}

/// Collect static record-field reads (`Core::Proj`) and writes (fields differing from
/// a pass-through projection in record construction) on a compiled Core function.
/// Tracks `let t = s.slot` pass-through bindings so unchanged record copy fields
/// (`Sys { owner = s.owner, left = 1, right = s.right }`) are not spuriously counted
/// as reads or writes, enabling exact footprint Partial Order Reduction.
#[crate::grows_stack]
fn analyze_core_footprint(
    body: &Core,
    state_param: Option<LocalId>,
    state_ctor: Option<&str>,
    passthrough: &mut HashMap<LocalId, usize>,
    out: &mut ActionFootprint,
) {
    match body {
        Core::Var(l) => {
            if let Some(&slot) = passthrough.get(l) {
                // Used outside a pass-through slot of the state record ctor -> real read.
                out.reads.insert(slot);
            }
        }
        Core::Proj(scrut, field) => {
            if state_param.is_none() || matches!(&**scrut, Core::Var(l) if Some(*l) == state_param) {
                out.reads.insert(field.slot);
            }
            analyze_core_footprint(scrut, state_param, state_ctor, passthrough, out);
        }
        Core::App(f, args) => {
            if let Core::Ctor(cid, _) = &**f {
                let is_state_ctor = state_ctor.map_or(true, |sc| cid.0 == sc || cid.0.ends_with(&format!(".{sc}")));
                if is_state_ctor {
                    for (slot, arg) in args.iter().enumerate() {
                        let unchanged_proj = matches!(
                            arg,
                            Core::Proj(scrut, pf)
                                if pf.slot == slot
                                    && (state_param.is_none()
                                        || matches!(&**scrut, Core::Var(l) if Some(*l) == state_param))
                        );
                        let unchanged_var = matches!(
                            arg,
                            Core::Var(l) if passthrough.get(l) == Some(&slot)
                        );
                        if !unchanged_proj && !unchanged_var {
                            out.writes.insert(slot);
                            analyze_core_footprint(arg, state_param, state_ctor, passthrough, out);
                        }
                    }
                    return;
                }
            }
            if let Core::Global(g, _) = &**f {
                let short = g.0.rsplit('.').next().unwrap_or(&g.0);
                if !matches!(short, "Some" | "None" | "Cons" | "Nil")
                    && args.iter().any(|a| matches!(a, Core::Var(l) if Some(*l) == state_param))
                {
                    out.opaque = true;
                }
            }
            analyze_core_footprint(f, state_param, state_ctor, passthrough, out);
            for a in args {
                analyze_core_footprint(a, state_param, state_ctor, passthrough, out);
            }
        }
        Core::Let(v, _, rhs, body) => {
            // Check for `let v = s.slot` pass-through candidate: defer marking `slot` as read
            // until `v` is actually used outside slot `slot` of the state constructor.
            if let Core::Proj(scrut, pf) = &**rhs {
                if state_param.is_none() || matches!(&**scrut, Core::Var(l) if Some(*l) == state_param) {
                    passthrough.insert(*v, pf.slot);
                    analyze_core_footprint(body, state_param, state_ctor, passthrough, out);
                    passthrough.remove(v);
                    return;
                }
            }
            analyze_core_footprint(rhs, state_param, state_ctor, passthrough, out);
            analyze_core_footprint(body, state_param, state_ctor, passthrough, out);
        }
        Core::If(c, t, e) => {
            analyze_core_footprint(c, state_param, state_ctor, passthrough, out);
            analyze_core_footprint(&t.body, state_param, state_ctor, passthrough, out);
            analyze_core_footprint(&e.body, state_param, state_ctor, passthrough, out);
        }
        Core::Case { scrut, alts } => {
            analyze_core_footprint(scrut, state_param, state_ctor, passthrough, out);
            for alt in alts {
                analyze_core_footprint(&alt.body, state_param, state_ctor, passthrough, out);
            }
        }
        Core::Lam { env, .. } => {
            for e in env {
                analyze_core_footprint(e, state_param, state_ctor, passthrough, out);
            }
        }
        _ => {}
    }
}

/// Reusable iterative Tarjan SCC workspace (generation-stamped, zero recursion)
/// so large state spaces (up to 262,144+ states) never stack overflow or incur
/// O(N) re-initialization overhead per Emerson-Lei refinement step.
struct TarjanScratch {
    allowed_gen: Vec<u32>,
    index_gen: Vec<u32>,
    indices: Vec<usize>,
    lowlink: Vec<usize>,
    on_stack: Vec<bool>,
    tarjan_stack: Vec<usize>,
    dfs_stack: Vec<(usize, usize)>,
    gen: u32,
}

impl TarjanScratch {
    #[crate::grows_stack]
    fn new(n: usize) -> Self {
        Self {
            allowed_gen: vec![0; n],
            index_gen: vec![0; n],
            indices: vec![0; n],
            lowlink: vec![0; n],
            on_stack: vec![false; n],
            tarjan_stack: Vec::new(),
            dfs_stack: Vec::new(),
            gen: 0,
        }
    }

    fn sccs_over(
        &mut self,
        nodes: &[usize],
        edges: &[Vec<(usize, String, usize)>],
    ) -> Vec<Vec<usize>> {
        self.gen = self.gen.wrapping_add(1);
        if self.gen == 0 {
            self.allowed_gen.fill(0);
            self.index_gen.fill(0);
            self.gen = 1;
        }
        let g = self.gen;
        for &u in nodes {
            self.allowed_gen[u] = g;
        }
        let mut next_index = 0usize;
        let mut sccs = Vec::new();
        self.tarjan_stack.clear();
        self.dfs_stack.clear();

        for &start in nodes {
            if self.index_gen[start] == g {
                continue;
            }
            self.index_gen[start] = g;
            self.indices[start] = next_index;
            self.lowlink[start] = next_index;
            next_index += 1;
            self.tarjan_stack.push(start);
            self.on_stack[start] = true;
            self.dfs_stack.push((start, 0));

            while let Some((v_ref, ei)) = self.dfs_stack.last_mut() {
                let v = *v_ref;
                let es = &edges[v];
                if *ei < es.len() {
                    let w = es[*ei].2;
                    *ei += 1;
                    if self.allowed_gen[w] != g {
                        continue;
                    }
                    if self.index_gen[w] != g {
                        self.index_gen[w] = g;
                        self.indices[w] = next_index;
                        self.lowlink[w] = next_index;
                        next_index += 1;
                        self.tarjan_stack.push(w);
                        self.on_stack[w] = true;
                        self.dfs_stack.push((w, 0));
                    } else if self.on_stack[w] {
                        self.lowlink[v] = self.lowlink[v].min(self.indices[w]);
                    }
                } else {
                    self.dfs_stack.pop();
                    if self.lowlink[v] == self.indices[v] {
                        let mut comp = Vec::new();
                        while let Some(w) = self.tarjan_stack.pop() {
                            self.on_stack[w] = false;
                            comp.push(w);
                            if w == v {
                                break;
                            }
                        }
                        sccs.push(comp);
                    }
                    if let Some(&(parent, _)) = self.dfs_stack.last() {
                        self.lowlink[parent] = self.lowlink[parent].min(self.lowlink[v]);
                    }
                }
            }
        }
        sccs
    }
}

/// Iterative Tarjan's Strongly Connected Components over an induced subgraph `allowed`.
fn tarjan_sccs(
    n: usize,
    edges: &[Vec<(usize, String, usize)>],
    allowed: &[bool],
) -> Vec<Vec<usize>> {
    let nodes: Vec<usize> = (0..n).filter(|&u| allowed[u]).collect();
    TarjanScratch::new(n).sccs_over(&nodes, edges)
}

/// Find a fair violating cycle (or fair deadlocked state) inside `allowed` reachable from `starts`.
/// Uses Emerson-Lei iterative fair-SCC filtering for action-level (`WF`/`SF`) and per-instance
/// (`fair_each` / `strong_fair_each`) fairness obligations.
/// Returns `Some((entry_state, cycle_edges))` where `cycle_edges` is empty for a fair deadlock
/// or a non-empty closed cycle `[(label, next_state), ...]` starting and ending at `entry_state`.
fn find_fair_violating_lasso(
    machine: &ExploredMachine,
    starts: &[usize],
    allowed_init: &[bool],
    weak_fair: &HashSet<usize>,
    strong_fair: &HashSet<usize>,
    weak_fair_each: &HashSet<usize>,
    strong_fair_each: &HashSet<usize>,
) -> Option<(usize, Vec<(String, usize)>)> {
    let n = machine.states.len();
    // Compute states reachable from `starts` staying strictly inside `allowed_init`.
    let mut reachable = vec![false; n];
    let mut reach_nodes = Vec::new();
    let mut queue = std::collections::VecDeque::new();
    for &s in starts {
        if allowed_init[s] && !reachable[s] {
            reachable[s] = true;
            reach_nodes.push(s);
            queue.push_back(s);
        }
    }
    while let Some(u) = queue.pop_front() {
        for &(_, _, v) in &machine.edges[u] {
            if allowed_init[v] && !reachable[v] {
                reachable[v] = true;
                reach_nodes.push(v);
                queue.push_back(v);
            }
        }
    }

    // 1. Check deadlocked states inside `reachable`: a deadlocked state has no enabled
    // actions, so WF, SF, fair_each, and strong_fair_each are vacuously satisfied.
    for &s in &reach_nodes {
        if machine.edges[s].is_empty() {
            return Some((s, Vec::new()));
        }
    }

    // 2. Iteratively filter SCCs in `reachable` until we find a non-trivial SCC that
    // satisfies every action-level and per-instance WF/SF obligation (Emerson-Lei).
    let mut tarjan = TarjanScratch::new(n);
    let mut worklist: Vec<Vec<usize>> = tarjan.sccs_over(&reach_nodes, &machine.edges);
    let mut in_scc_gen = vec![0u32; n];
    let mut scc_gen = 0u32;
    let check_action_fair = !weak_fair.is_empty() || !strong_fair.is_empty();
    let check_inst_fair = !weak_fair_each.is_empty() || !strong_fair_each.is_empty();

    while let Some(scc) = worklist.pop() {
        scc_gen = scc_gen.wrapping_add(1);
        if scc_gen == 0 {
            in_scc_gen.fill(0);
            scc_gen = 1;
        }
        for &u in &scc {
            in_scc_gen[u] = scc_gen;
        }
        // A single state without a self-loop is not a cycle.
        let has_internal_edge = scc.iter().any(|&u| {
            machine.edges[u].iter().any(|&(_, _, v)| in_scc_gen[v] == scc_gen)
        });
        if !has_internal_edge {
            continue;
        }

        // Collect actions (and concrete `(action_idx, label)` instances) fired inside `scc`.
        let mut taken_in_scc: HashSet<usize> = HashSet::new();
        let mut taken_inst_in_scc: HashSet<(usize, &str)> = HashSet::new();
        if check_action_fair || check_inst_fair {
            for &u in &scc {
                for (act, lbl, v) in &machine.edges[u] {
                    if in_scc_gen[*v] == scc_gen {
                        if check_action_fair {
                            taken_in_scc.insert(*act);
                        }
                        if check_inst_fair {
                            taken_inst_in_scc.insert((*act, lbl.as_str()));
                        }
                    }
                }
            }
        }

        // Check Action-Level Weak Fairness: if `a` is enabled in EVERY state of `scc`, it must be taken in `scc`.
        let mut violated_wf = false;
        for &a in weak_fair {
            if !taken_in_scc.contains(&a)
                && scc.iter().all(|&u| machine.action_enabled_at(u, a))
            {
                violated_wf = true;
                break;
            }
        }
        // Check Per-Instance Weak Fairness (`fair_each`):
        // Reject `scc` if there exists ANY `(act, param_tuple)` enabled at EVERY state in `scc`
        // without any edge inside `scc` firing `(act, param_tuple)`.
        if !violated_wf && !weak_fair_each.is_empty() {
            let first = scc[0];
            let mut checked_insts: HashSet<(usize, &str)> = HashSet::new();
            for (act, lbl, _) in &machine.edges[first] {
                let key = (*act, lbl.as_str());
                if weak_fair_each.contains(act)
                    && !taken_inst_in_scc.contains(&key)
                    && checked_insts.insert(key)
                    && scc[1..].iter().all(|&u| machine.instance_enabled_at(u, *act, lbl))
                {
                    violated_wf = true;
                    break;
                }
            }
        }
        if violated_wf {
            // No sub-SCC of `scc` can avoid a continuously-enabled un-taken obligation either.
            continue;
        }

        // Check Action-Level Strong Fairness: if `a` is enabled in ANY state of `scc`, it must be taken in `scc`.
        let mut bad_sf_action: Option<usize> = None;
        for &a in strong_fair {
            if !taken_in_scc.contains(&a)
                && scc.iter().any(|&u| machine.action_enabled_at(u, a))
            {
                bad_sf_action = Some(a);
                break;
            }
        }
        if let Some(a) = bad_sf_action {
            let remaining: Vec<usize> = scc
                .into_iter()
                .filter(|&u| !machine.action_enabled_at(u, a))
                .collect();
            if !remaining.is_empty() {
                worklist.extend(tarjan.sccs_over(&remaining, &machine.edges));
            }
            continue;
        }

        // Check Per-Instance Strong Fairness (`strong_fair_each`):
        // Prune all states of `scc` where `(act, param_tuple)` is enabled whenever no internal edge
        // of `scc` fires `(act, param_tuple)`, then re-decompose the remaining subgraph.
        if !strong_fair_each.is_empty() {
            let mut bad_sf_inst: Option<(usize, String)> = None;
            'sf_each: for &u in &scc {
                for (act, lbl, _) in &machine.edges[u] {
                    if strong_fair_each.contains(act)
                        && !taken_inst_in_scc.contains(&(*act, lbl.as_str()))
                    {
                        bad_sf_inst = Some((*act, lbl.clone()));
                        break 'sf_each;
                    }
                }
            }
            if let Some((act, lbl)) = bad_sf_inst {
                let remaining: Vec<usize> = scc
                    .into_iter()
                    .filter(|&u| !machine.instance_enabled_at(u, act, &lbl))
                    .collect();
                if !remaining.is_empty() {
                    worklist.extend(tarjan.sccs_over(&remaining, &machine.edges));
                }
                continue;
            }
        }

        // This SCC satisfies EVERY WF, WF-each, SF, and SF-each constraint! Extract a concrete closed cycle.
        let entry = scc[0];
        let mut cycle = Vec::new();
        if let Some((_, first_label, first_next)) = machine.edges[entry]
            .iter()
            .find(|(_, _, v)| in_scc_gen[*v] == scc_gen)
            .cloned()
        {
            cycle.push((first_label, first_next));
            if first_next != entry {
                let mut parent: HashMap<usize, (usize, String)> = HashMap::new();
                let mut q = std::collections::VecDeque::new();
                q.push_back(first_next);
                let mut seen: HashSet<usize> = HashSet::from([first_next]);
                while let Some(u) = q.pop_front() {
                    if u == entry {
                        break;
                    }
                    for (_, lbl, v) in &machine.edges[u] {
                        if in_scc_gen[*v] == scc_gen && seen.insert(*v) {
                            parent.insert(*v, (u, lbl.clone()));
                            q.push_back(*v);
                        }
                    }
                }
                let mut tail = Vec::new();
                let mut cur = entry;
                while cur != first_next {
                    if let Some((prev, lbl)) = parent.get(&cur) {
                        tail.push((lbl.clone(), cur));
                        cur = *prev;
                    } else {
                        break;
                    }
                }
                tail.reverse();
                cycle.extend(tail);
            }
        }
        return Some((entry, cycle));
    }

    None
}

/// Resolve an attribute's machine target against the explored machines. A
/// qualified target (`mm.mn` or `mm/mn`) names exactly that machine. A bare
/// name resolves lexically: a machine of that name in the attribute's own
/// module wins, and otherwise the name must be unique across the build. A
/// typo or a remaining collision refuses instead of silently checking nothing
/// (or checking the wrong machine).
fn resolve_machine_target(
    order: &[(String, String)],
    pending: &PendingTemporalAttr,
    attr: &str,
) -> Result<(String, String)> {
    let (target, span) = (pending.target.as_str(), pending.span);
    let mut matches: Vec<&(String, String)> = order
        .iter()
        .filter(|(mm, mn)| {
            mn == target || format!("{mm}.{mn}") == target || format!("{mm}/{mn}") == target
        })
        .collect();
    if matches.len() > 1 && !target.contains(['.', '/']) {
        let own: Vec<&(String, String)> =
            matches.iter().copied().filter(|(mm, _)| *mm == pending.module).collect();
        if own.len() == 1 {
            matches = own;
        }
    }
    match matches.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(Error::at(
            span,
            format!("E-MACHINE-NOT-FOUND: `#[{attr}({target})]` names no machine explored in this build"),
        )),
        _ => Err(Error::at(
            span,
            format!(
                "E-MACHINE-AMBIGUOUS: `#[{attr}({target})]` names {} machines ({}); qualify the target with its module",
                matches.len(),
                matches
                    .iter()
                    .map(|(m, n)| format!("{m}.{n}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

impl Checker {
    /// Check all declared `machine`s, their temporal `contract`s, and `refines`
    /// simulation witnesses after module bodies have been elaborated.
    fn check_machines_and_refines(&mut self) -> Result<()> {
        self.check_machines_and_refines_mode(true, None)
    }

    /// Run machine exploration, contract verification, and refinement verification.
    /// When `fail_fast` is `true`, returns the first error (normal `cinch check` mode).
    /// When `fail_fast` is `false`, records every pass/fail verdict on `self.machine_reports`
    /// so CLI (`cinch model`), REPL (`:machines`/`:explore`/`:trace`), and LSP hover can
    /// inspect broken models without aborting on the first violation.
    fn check_machines_and_refines_mode(
        &mut self,
        fail_fast: bool,
        trace_query: Option<&(String, ast::Term)>,
    ) -> Result<()> {
        let pending_machines = std::mem::take(&mut self.pending_machines);
        if pending_machines.is_empty() {
            // An attribute with no machine to check would otherwise verify
            // nothing: the attribute names a machine in this build or it is an
            // error, never silently unchecked. A `#[recurrence(f)]` left over
            // here names a definition instead: it is the definition-recursion
            // form, and its claim attaches to the definition it names.
            if let Some(attr) = self.pending_temporal_attrs.first() {
                let message = if matches!(attr.kind, TemporalAttrKind::Recurrence { .. }) {
                    format!(
                        "E-RECURRENCE-NOT-FOUND: `#[recurrence({})]` on `{}.{}` names neither a machine nor a recursive definition checked in this build: a `#[recurrence]` names a machine (`[]<> P` over its fair runs) or a recursive definition whose cycles re-establish the predicate",
                        attr.target, attr.module, attr.function
                    )
                } else {
                    format!(
                        "E-MACHINE-NOT-FOUND: `#[{}]` on `{}.{}` names no machine in this build",
                        attr.kind.attr_name(),
                        attr.module,
                        attr.function
                    )
                };
                return Err(Error::at(attr.span, message));
            }
            return Ok(());
        }
        let saved_module = self.current_module.clone();
        let saved_visible = self.visible.clone();
        self.visible = self.module_names.iter().cloned().collect();

        let mut order: Vec<(String, String)> = Vec::new();
        let mut explored: HashMap<(String, String), ExploredMachine> = HashMap::new();
        for (module, decl) in &pending_machines {
            self.current_module = module.clone();
            match self.check_and_explore_machine(module, decl) {
                Ok(m) => {
                    let key = (module.clone(), decl.name.text.clone());
                    order.push(key.clone());
                    explored.insert(key, m);
                }
                Err(e) => {
                    if fail_fast {
                        self.current_module = saved_module;
                        self.visible = saved_visible;
                        return Err(e);
                    }
                }
            }
        }

        if let Some((qname, pred_term)) = trace_query {
            if let Some(m) = explored
                .values()
                .find(|m| &m.name == qname || &format!("{}.{}", m.module, m.name) == qname)
            {
                self.current_module = m.module.clone();
                let preds = self.eval_machine_predicate(m, pred_term, "trace", None)?;
                if let Some(idx) = preds.iter().position(|&ok| ok) {
                    self.machine_trace_result = Some((idx, m.trace_to(idx).join("\n")));
                }
            }
        }

        for key in &order {
            if let Some(m) = explored.get(key) {
                let full_sym = format!("{}.{}", m.module, m.name);
                if fail_fast && m.capped && (crate::driver::env_model_fail_on_capped() || self.critical_machines.contains(&full_sym)) {
                    self.current_module = saved_module;
                    self.visible = saved_visible;
                    return Err(Error::at(
                        m.span,
                        format!(
                            "{}machine `{}.{}` hit state exploration cap (`max_states = {}`, explored {} states); raise `max_states` or unset `CINCH_MODEL_FAIL_ON_CAPPED`",
                            if self.critical_machines.contains(&full_sym) { "#[critical] " } else { "" },
                            m.module,
                            m.name,
                            m.max_states,
                            m.states.len()
                        ),
                    ));
                }
            }
        }

        // Verify the temporal contract attributes. Each is verified exactly as
        // the retired `contract`/`refines` declarations were: the predicate is
        // the annotated function's own body, and the machine is the one the
        // attribute names.
        let temporal_attrs = std::mem::take(&mut self.pending_temporal_attrs);
        // A liveness, recurrence or stability claim constrains fair runs, so a
        // refinement *from* the machine it names must preserve liveness (safety
        // alone would let an infinite silent stutter pass). Mark the targets
        // before any attribute is checked: a `#[refines]` may be declared
        // before the claim that makes its abstract machine liveness-bearing.
        for attr in &temporal_attrs {
            if matches!(
                attr.kind,
                TemporalAttrKind::Liveness { .. }
                    | TemporalAttrKind::Recurrence { .. }
                    | TemporalAttrKind::Stable
            ) {
                if let Some(key) = resolve_machine_target(&order, attr, attr.kind.attr_name()).ok() {
                    if let Some(m) = explored.get_mut(&key) {
                        m.has_liveness = true;
                    }
                }
            }
        }
        for attr in &temporal_attrs {
            self.set_scope(&attr.module);
            self.machine_refs.entry(attr.module.clone()).or_default()
                .push((attr.module.clone(), attr.function.clone()));
            let res = match &attr.kind {
                TemporalAttrKind::Invariant => self.check_invariant_attr(&mut explored, &order, attr),
                TemporalAttrKind::DeadlockFree => {
                    self.check_deadlock_free_attr(&mut explored, &order, attr)
                }
                TemporalAttrKind::Stable => {
                    self.check_stable_attr(&mut explored, &order, attr)
                }
                TemporalAttrKind::Liveness { .. } => {
                    self.check_liveness_attr(&mut explored, &order, attr)
                }
                TemporalAttrKind::Recurrence { .. } => {
                    self.check_recurrence_attr(&mut explored, &order, attr)
                }
                TemporalAttrKind::Refines { .. } => {
                    self.check_refines_attr(&mut explored, &order, attr)
                }
            };
            if let Err(e) = res {
                if fail_fast {
                    self.current_module = saved_module;
                    self.visible = saved_visible;
                    return Err(e);
                }
            }
        }

        for key in &order {
            if let Some(m) = explored.get(key) {
                self.machine_reports.push(m.to_report());
            }
        }

        self.current_module = saved_module;
        self.visible = saved_visible;
        Ok(())
    }

    /// The predicate a temporal attribute attaches to: the annotated function
    /// itself, as a term. The surface retired `from = ...` (and the `contract`
    /// block's `always = ...`), so the body is the only spelling of the
    /// predicate and there is nothing to keep in sync.
    fn temporal_predicate_term(&self, attr: &PendingTemporalAttr) -> ast::Term {
        ast::Term::Var(ast::VarPath {
            quals: Vec::new(),
            name: ast::Name::new(&attr.function, attr.span),
        })
    }

    /// Evaluate the predicate of one temporal attribute over every explored
    /// state of its machine.
    fn eval_attr_predicate(
        &mut self,
        machine: &ExploredMachine,
        attr: &PendingTemporalAttr,
        term: &ast::Term,
    ) -> Result<Vec<bool>> {
        self.eval_machine_predicate(machine, term, &attr.function, Some(&attr.module))
    }

    /// Record a passed contract on the machine and in the manifest rows /
    /// interface contract facts.
    fn record_temporal_pass(
        &mut self,
        machine: &mut ExploredMachine,
        attr: &PendingTemporalAttr,
        kind: &str,
        formula: String,
        assumptions: Vec<String>,
        detail: String,
    ) {
        let display = format!("{}.{}", machine.module, machine.name);
        machine.contract_reports.push(MachineContractReport {
            name: attr.function.clone(),
            kind: kind.to_string(),
            formula: formula.clone(),
            assumptions: assumptions.clone(),
            passed: true,
            detail: detail.clone(),
            span: attr.span,
        });
        let mut sorted = assumptions.clone();
        sorted.sort();
        sorted.dedup();
        self.temporal_rows.push(TemporalRow {
            definition: format!("{}.{}", attr.module, attr.function),
            contract: attr.function.clone(),
            kind: kind.to_string(),
            formula: formula.clone(),
            result: detail,
            assumptions,
        });
        // Inspection reports include partial searches. A partial graph
        // cannot establish a property over all reachable states.
        if !machine.capped {
            self.machine_contracts.entry(attr.module.clone()).or_default().push(crate::interface::ContractFact {
                name: attr.function.clone(),
                kind: format!("machine/{kind}"),
                formula: format!("{display}: {formula}"),
                assumptions: sorted,
            });
        }
    }

    /// Record a failed contract on the machine (so non-fail-fast inspection
    /// shows the violation) and build the error.
    fn temporal_failure(
        &mut self,
        explored: &mut HashMap<(String, String), ExploredMachine>,
        mkey: &(String, String),
        attr: &PendingTemporalAttr,
        kind: &str,
        formula: String,
        assumptions: Vec<String>,
        message: String,
    ) -> Error {
        if let Some(m) = explored.get_mut(mkey) {
            m.contract_reports.push(MachineContractReport {
                name: attr.function.clone(),
                kind: kind.to_string(),
                formula,
                assumptions,
                passed: false,
                detail: message.clone(),
                span: attr.span,
            });
        }
        Error::at(attr.span, message)
    }

    /// `#[invariant(M)] n: S -> Bool`: `always P` over every reachable state.
    fn check_invariant_attr(
        &mut self,
        explored: &mut HashMap<(String, String), ExploredMachine>,
        order: &[(String, String)],
        attr: &PendingTemporalAttr,
    ) -> Result<()> {
        let mkey = resolve_machine_target(order, attr, "invariant")?;
        self.current_module = attr.module.clone();
        let term = self.temporal_predicate_term(attr);
        let (preds, states_len, machine_module) = {
            let m = explored.get(&mkey).unwrap();
            let preds = self.eval_attr_predicate(m, attr, &term)?;
            (preds, m.states.len(), m.module.clone())
        };
        let bad = preds.iter().position(|&ok| !ok);
        let formula = format!("always ({})", attr.function);
        let detail = match bad {
            None => format!("verified across {states_len} states"),
            Some(idx) => {
                let trace = explored.get(&mkey).unwrap().trace_to(idx).join(" -> ");
                format!(
                    "temporal safety violation in `{machine_module}.{}` (invariant `{}`): `{formula}` is falsified at State {idx}:\n{trace}",
                    mkey.1, attr.function
                )
            }
        };
        if let Some(idx) = bad {
            let _ = idx;
            return Err(self.temporal_failure(
                explored,
                &mkey,
                attr,
                "Invariant",
                formula,
                Vec::new(),
                detail,
            ));
        }
        let m = explored.get_mut(&mkey).unwrap();
        self.record_temporal_pass(m, attr, "Invariant", formula, Vec::new(), detail);
        Ok(())
    }

    /// `#[deadlock-free(M)] n: S -> Bool`: every reachable state where the
    /// function holds has an enabled action. (`deadlock_free (P)` of the
    /// retired contract surface, with `P` the annotated predicate.)
    fn check_deadlock_free_attr(
        &mut self,
        explored: &mut HashMap<(String, String), ExploredMachine>,
        order: &[(String, String)],
        attr: &PendingTemporalAttr,
    ) -> Result<()> {
        let mkey = resolve_machine_target(order, attr, "deadlock-free")?;
        self.current_module = attr.module.clone();
        let term = self.temporal_predicate_term(attr);
        let (preds, deadlocked, states_len, machine_module) = {
            let m = explored.get(&mkey).unwrap();
            let preds = self.eval_attr_predicate(m, attr, &term)?;
            let deadlocked: Option<usize> = (0..m.states.len())
                .find(|&s| m.edges[s].is_empty() && preds[s]);
            (preds, deadlocked, m.states.len(), m.module.clone())
        };
        let _ = preds;
        let formula = format!("deadlock_free ({})", attr.function);
        let detail = match deadlocked {
            None => format!("verified across {states_len} states"),
            Some(s) => {
                let trace = explored.get(&mkey).unwrap().trace_to(s).join("\n");
                format!(
                    "temporal safety (deadlock): `#[deadlock-free]` on `{machine_module}.{}` (predicate `{}`) found a deadlocked state where the predicate holds (no enabled actions):\n{trace}",
                    mkey.1, attr.function
                )
            }
        };
        if deadlocked.is_some() {
            return Err(self.temporal_failure(
                explored,
                &mkey,
                attr,
                "DeadlockFree",
                formula,
                Vec::new(),
                detail,
            ));
        }
        let m = explored.get_mut(&mkey).unwrap();
        self.record_temporal_pass(m, attr, "DeadlockFree", formula, Vec::new(), detail);
        Ok(())
    }

    /// `#[stable(M)] n: S -> Bool`: `<>[] P`, the predicate once true survives
    /// every fair step. Verified as no reachable fair cycle visits a state
    /// where `P` is false (the stability check of the retired contract
    /// surface).
    fn check_stable_attr(
        &mut self,
        explored: &mut HashMap<(String, String), ExploredMachine>,
        order: &[(String, String)],
        attr: &PendingTemporalAttr,
    ) -> Result<()> {
        let mkey = resolve_machine_target(order, attr, "stable")?;
        self.current_module = attr.module.clone();
        let term = self.temporal_predicate_term(attr);
        let preds = {
            let m = explored.get(&mkey).unwrap();
            self.eval_attr_predicate(m, attr, &term)?
        };
        let formula = format!("stable ({})", attr.function);
        let violation = {
            let m = explored.get(&mkey).unwrap();
            let n = m.states.len();
            let all = vec![true; n];
            let sccs = tarjan_sccs(n, &m.edges, &all);
            let mut found: Option<(usize, Vec<(String, usize)>)> = None;
            for scc in sccs {
                if !scc.iter().any(|&s| !preds[s]) {
                    continue;
                }
                let mut sub = vec![false; n];
                for &u in &scc {
                    sub[u] = true;
                }
                if let Some(hit) = find_fair_violating_lasso(
                    m,
                    &scc,
                    &sub,
                    &m.fair,
                    &m.strong_fair,
                    &m.fair_each,
                    &m.strong_fair_each,
                ) {
                    found = Some(hit);
                    break;
                }
            }
            found.map(|(entry, cycle)| self.format_lasso_trace(m, entry, &cycle))
        };
        if let Some(trace) = violation {
            let message = format!(
                "temporal stability violation in `{}.{}` (stable `{}`): `{formula}` fails because `!P` recurs along a fair execution:\n{trace}",
                attr.module, mkey.1, attr.function
            );
            return Err(self.temporal_failure(
                explored,
                &mkey,
                attr,
                "Stability",
                formula,
                Vec::new(),
                message,
            ));
        }
        let detail = {
            let m = explored.get(&mkey).unwrap();
            format!("model-checked stability ({} states; 0 violations)", m.states.len())
        };
        let m = explored.get_mut(&mkey).unwrap();
        self.record_temporal_pass(m, attr, "Stability", formula, Vec::new(), detail);
        Ok(())
    }

    /// `#[liveness(M, to = Q)] n: S -> Bool`: `leads_to P ~> Q` under the
    /// machine's fairness, with an optional assume-guarantee environment
    /// predicate. Without `to`, the contract is `eventually P`.
    ///
    /// The optional `fair` / `strong_fair` / `fair_each` / `strong_fair_each`
    /// clauses add fairness obligations to the machine's own; `assume = A`
    /// restricts reachability to paths whose every state satisfies `A`, and a
    /// contract whose `assume` no reachable state satisfies is vacuous and
    /// refused rather than passed.
    fn check_liveness_attr(
        &mut self,
        explored: &mut HashMap<(String, String), ExploredMachine>,
        order: &[(String, String)],
        attr: &PendingTemporalAttr,
    ) -> Result<()> {
        let TemporalAttrKind::Liveness {
            to,
            assume,
            fair,
            strong_fair,
            fair_each,
            strong_fair_each,
        } = &attr.kind
        else {
            unreachable!("check_liveness_attr on a non-liveness attribute")
        };
        let mkey = resolve_machine_target(order, attr, "liveness")?;
        self.current_module = attr.module.clone();

        let mut weak_fair = explored.get(&mkey).unwrap().fair.clone();
        let mut strong = explored.get(&mkey).unwrap().strong_fair.clone();
        let mut weak_each = explored.get(&mkey).unwrap().fair_each.clone();
        let mut strong_each = explored.get(&mkey).unwrap().strong_fair_each.clone();
        let mut assumptions: Vec<String> = Vec::new();
        let mut add_fair = |names: &[ast::Name],
                            set: &mut HashSet<usize>,
                            label: &str,
                            actions: &[String],
                            assumptions: &mut Vec<String>|
         -> Result<()> {
            for a in names {
                let Some(idx) = actions.iter().position(|act| act == &a.text) else {
                    return Err(Error::at(
                        a.span,
                        format!(
                            "`#[liveness]` on `{}.{}`: unknown `{label}` action `{}`",
                            attr.module, attr.function, a.text
                        ),
                    ));
                };
                set.insert(idx);
                assumptions.push(format!("{label} {}", a.text));
            }
            Ok(())
        };
        let action_names: Vec<String> = explored
            .get(&mkey)
            .unwrap()
            .actions
            .iter()
            .map(|a| a.name.clone())
            .collect();
        add_fair(fair, &mut weak_fair, "weak_fair", &action_names, &mut assumptions)?;
        add_fair(strong_fair, &mut strong, "strong_fair", &action_names, &mut assumptions)?;
        add_fair(fair_each, &mut weak_each, "fair_each", &action_names, &mut assumptions)?;
        add_fair(
            strong_fair_each,
            &mut strong_each,
            "strong_fair_each",
            &action_names,
            &mut assumptions,
        )?;

        let pred_term = self.temporal_predicate_term(attr);
        let p_vals = {
            let m = explored.get(&mkey).unwrap();
            self.eval_attr_predicate(m, attr, &pred_term)?
        };
        let q_vals = match to {
            Some(q) => {
                let m = explored.get(&mkey).unwrap();
                self.eval_attr_predicate(m, attr, q)?
            }
            None => p_vals.clone(),
        };
        let assume_vals = match assume {
            Some(a) => {
                let m = explored.get(&mkey).unwrap();
                let vals = self.eval_attr_predicate(m, attr, a)?;
                assumptions.push(format!("assume ({})", render_formula_term(a)));
                Some(vals)
            }
            None => None,
        };

        // Assume-guarantee environment: the states reachable along paths
        // whose every state satisfies the environment predicate.
        let n = p_vals.len();
        let env_ok: Vec<bool> = match &assume_vals {
            Some(v) => v.clone(),
            None => vec![true; n],
        };
        let env_reachable: Vec<bool> = {
            let m = explored.get(&mkey).unwrap();
            let mut reach = vec![false; n];
            if n > 0 && env_ok[0] {
                let mut q = std::collections::VecDeque::from([0usize]);
                reach[0] = true;
                while let Some(u) = q.pop_front() {
                    for &(_, _, v) in &m.edges[u] {
                        if env_ok[v] && !reach[v] {
                            reach[v] = true;
                            q.push_back(v);
                        }
                    }
                }
            }
            reach
        };
        if assume_vals.is_some() && !env_reachable.iter().any(|&b| b) {
            let formula = match to {
                Some(q) => format!(
                    "leads_to ({}) ~> ({})",
                    render_formula_term(&pred_term),
                    render_formula_term(q)
                ),
                None => format!("eventually ({})", render_formula_term(&pred_term)),
            };
            return Err(self.temporal_failure(
                explored,
                &mkey,
                attr,
                "Liveness",
                formula,
                assumptions,
                format!(
                    "vacuous temporal contract `{}` on `{}.{}`: `assume` predicate is satisfied by 0 reachable states",
                    attr.function, attr.module, mkey.1
                ),
            ));
        }

        let formula = match to {
            Some(q) => format!(
                "leads_to ({}) ~> ({})",
                render_formula_term(&pred_term),
                render_formula_term(q)
            ),
            None => format!("eventually ({})", render_formula_term(&pred_term)),
        };

        let (violation, states_len) = {
            let m = explored.get(&mkey).unwrap();
            if to.is_none() {
                // `eventually P` from init: a fair cycle or fair deadlock that
                // never reaches P.
                let allowed: Vec<bool> = (0..n).map(|s| env_reachable[s] && !p_vals[s]).collect();
                let starts: Vec<usize> = if !allowed.is_empty() && allowed[0] { vec![0] } else { Vec::new() };
                let found = find_fair_violating_lasso(
                    m,
                    &starts,
                    &allowed,
                    &weak_fair,
                    &strong,
                    &weak_each,
                    &strong_each,
                );
                let viol = found.map(|(entry, cycle)| self.format_lasso_trace(m, entry, &cycle));
                (viol, m.states.len())
            } else {
                // `P ~> Q`: a fair execution where P holds without ever
                // reaching Q.
                if !env_reachable.iter().zip(p_vals.iter()).any(|(&er, &pv)| er && pv) {
                    // A `leads_to` whose antecedent no reachable state
                    // satisfies verifies nothing: it is vacuous, and a
                    // vacuous contract is refused, never passed.
                    let message = format!(
                        "vacuous temporal contract `{}` on `{}.{}`: `leads_to` antecedent is unreachable in all {} explored states",
                        attr.function,
                        attr.module,
                        mkey.1,
                        m.states.len()
                    );
                    return Err(self.temporal_failure(
                        explored,
                        &mkey,
                        attr,
                        "Liveness",
                        formula,
                        assumptions,
                        message,
                    ));
                } else {
                    let allowed: Vec<bool> = (0..n).map(|s| env_reachable[s] && !q_vals[s]).collect();
                    let starts: Vec<usize> = (0..n)
                        .filter(|&s| env_reachable[s] && p_vals[s] && !q_vals[s])
                        .collect();
                    let found = find_fair_violating_lasso(
                        m,
                        &starts,
                        &allowed,
                        &weak_fair,
                        &strong,
                        &weak_each,
                        &strong_each,
                    );
                    let viol = found.map(|(entry, cycle)| self.format_lasso_trace(m, entry, &cycle));
                    (viol, m.states.len())
                }
            }
        };
        if let Some(trace) = violation {
            let message = format!(
                "temporal liveness violation in `{}.{}` (liveness `{}`): `{formula}` fails along a fair execution:\n{trace}",
                attr.module, mkey.1, attr.function
            );
            return Err(self.temporal_failure(
                explored,
                &mkey,
                attr,
                "Liveness",
                formula,
                assumptions,
                message,
            ));
        }
        let detail = format!("model-checked liveness ({states_len} states; 0 violations)");
        let m = explored.get_mut(&mkey).unwrap();
        self.record_temporal_pass(m, attr, "Liveness", formula, assumptions, detail);
        Ok(())
    }

    /// `#[recurrence(M, assume = A, fair = [...])] n: S -> Bool`: `[]<> P`
    /// over the machine `M`. No reachable fair cycle or fair deadlock may stay
    /// in `!P` (the check the retired `contract recurrence ... recur (P)` ran
    /// on a machine, core specification section 10). The optional clauses add
    /// fairness obligations to the machine's own, and `assume` restricts
    /// reachability to paths whose every state satisfies it; a claim no
    /// reachable state can satisfy is vacuous and refused, never passed.
    fn check_recurrence_attr(
        &mut self,
        explored: &mut HashMap<(String, String), ExploredMachine>,
        order: &[(String, String)],
        attr: &PendingTemporalAttr,
    ) -> Result<()> {
        let TemporalAttrKind::Recurrence {
            assume,
            fair,
            strong_fair,
            fair_each,
            strong_fair_each,
        } = &attr.kind
        else {
            unreachable!("check_recurrence_attr on a non-recurrence attribute")
        };
        let mkey = resolve_machine_target(order, attr, "recurrence")?;
        self.current_module = attr.module.clone();

        let mut weak_fair = explored.get(&mkey).unwrap().fair.clone();
        let mut strong = explored.get(&mkey).unwrap().strong_fair.clone();
        let mut weak_each = explored.get(&mkey).unwrap().fair_each.clone();
        let mut strong_each = explored.get(&mkey).unwrap().strong_fair_each.clone();
        let mut assumptions: Vec<String> = Vec::new();
        let action_names: Vec<String> = explored
            .get(&mkey)
            .unwrap()
            .actions
            .iter()
            .map(|a| a.name.clone())
            .collect();
        let add_fair = |names: &[ast::Name],
                            set: &mut HashSet<usize>,
                            label: &str,
                            assumptions: &mut Vec<String>|
         -> Result<()> {
            for a in names {
                let Some(idx) = action_names.iter().position(|act| act == &a.text) else {
                    return Err(Error::at(
                        a.span,
                        format!(
                            "`#[recurrence]` on `{}.{}`: unknown `{label}` action `{}`",
                            attr.module, attr.function, a.text
                        ),
                    ));
                };
                set.insert(idx);
                assumptions.push(format!("{label} {}", a.text));
            }
            Ok(())
        };
        add_fair(fair, &mut weak_fair, "weak_fair", &mut assumptions)?;
        add_fair(strong_fair, &mut strong, "strong_fair", &mut assumptions)?;
        add_fair(fair_each, &mut weak_each, "fair_each", &mut assumptions)?;
        add_fair(strong_fair_each, &mut strong_each, "strong_fair_each", &mut assumptions)?;

        let pred_term = self.temporal_predicate_term(attr);
        let p_vals = {
            let m = explored.get(&mkey).unwrap();
            self.eval_attr_predicate(m, attr, &pred_term)?
        };
        let assume_vals = match assume {
            Some(a) => {
                let m = explored.get(&mkey).unwrap();
                let vals = self.eval_attr_predicate(m, attr, a)?;
                assumptions.push(format!("assume ({})", render_formula_term(a)));
                Some(vals)
            }
            None => None,
        };
        let formula = format!("recur ({})", render_formula_term(&pred_term));

        let n = p_vals.len();
        let env_ok: Vec<bool> = match &assume_vals {
            Some(v) => v.clone(),
            None => vec![true; n],
        };
        let env_reachable: Vec<bool> = {
            let m = explored.get(&mkey).unwrap();
            let mut reach = vec![false; n];
            if n > 0 && env_ok[0] {
                let mut q = std::collections::VecDeque::from([0usize]);
                reach[0] = true;
                while let Some(u) = q.pop_front() {
                    for &(_, _, v) in &m.edges[u] {
                        if env_ok[v] && !reach[v] {
                            reach[v] = true;
                            q.push_back(v);
                        }
                    }
                }
            }
            reach
        };
        // A `[]<> P` claim no reachable state can satisfy says nothing about
        // the system: it is vacuous, and a vacuous contract is refused, never
        // passed (the retired checker's rule).
        if !env_reachable.iter().zip(p_vals.iter()).any(|(&er, &pv)| er && pv) {
            let message = format!(
                "vacuous temporal contract `{}` on `{}.{}`: `recur` predicate is satisfied by 0 reachable states",
                attr.function, attr.module, mkey.1
            );
            return Err(self.temporal_failure(
                explored,
                &mkey,
                attr,
                "Recurrence",
                formula,
                assumptions,
                message,
            ));
        }
        let (violation, states_len) = {
            let m = explored.get(&mkey).unwrap();
            // `[]<> P`: every reachable fair cycle (and every fair deadlock)
            // stays in `!P && env_ok` is a counterexample. Unlike
            // `eventually P` (which starts at `init`), the search starts from
            // every `!P` state: a run that reaches `!P` must leave it again.
            let allowed: Vec<bool> = (0..n).map(|s| env_reachable[s] && !p_vals[s]).collect();
            let starts: Vec<usize> = (0..n).filter(|&s| allowed[s]).collect();
            let found = find_fair_violating_lasso(
                m,
                &starts,
                &allowed,
                &weak_fair,
                &strong,
                &weak_each,
                &strong_each,
            );
            let viol = found.map(|(entry, cycle)| self.format_lasso_trace(m, entry, &cycle));
            (viol, m.states.len())
        };
        if let Some(trace) = violation {
            let message = format!(
                "temporal recurrence violation in `{}.{}` (recurrence `{}`): `{formula}` fails along a fair cycle that never re-establishes P:\n{trace}",
                attr.module, mkey.1, attr.function
            );
            return Err(self.temporal_failure(
                explored,
                &mkey,
                attr,
                "Recurrence",
                formula,
                assumptions,
                message,
            ));
        }
        let detail = format!("model-checked recurrence ({states_len} states; 0 violations)");
        let m = explored.get_mut(&mkey).unwrap();
        self.record_temporal_pass(m, attr, "Recurrence", formula, assumptions, detail);
        Ok(())
    }

    /// `#[refines(A)]` + `#[measure(g)]` on the view function: checked
    /// stuttering simulation, with the stuttering rank when given.
    fn check_refines_attr(
        &mut self,
        explored: &mut HashMap<(String, String), ExploredMachine>,
        order: &[(String, String)],
        attr: &PendingTemporalAttr,
    ) -> Result<()> {
        let TemporalAttrKind::Refines { measure } = &attr.kind else {
            unreachable!("check_refines_attr on a non-refines attribute")
        };
        let abs_key = resolve_machine_target(order, attr, "refines")?;
        self.current_module = attr.module.clone();
        let view_term = self.temporal_predicate_term(attr);
        // The concrete machine is the one whose state type is the view's
        // domain: `tls-view: TlsState -> AbsChannelState` refines from the
        // machine whose `state = TlsState`, in a module that may hold several
        // machines and several refinements. Nothing is guessed at: no machine
        // of that state type refuses, and several are ambiguous.
        let mut conc_candidates: Vec<(String, String)> = Vec::new();
        {
            let mut venv = Env::default();
            let (_, view_ty) = self.infer(&mut venv, &view_term)?;
            let view_ty = self.uni.zonk(&view_ty);
            if let Ty::Fun(dom, _, _, _) = &view_ty {
                let dom = self.uni.zonk(dom);
                for key in order.iter().filter(|k| k.0 == attr.module && **k != abs_key) {
                    if let Some(m) = explored.get(key) {
                        if crate::types::ty_eq(&self.uni.zonk(&m.state_ty), &dom) {
                            conc_candidates.push(key.clone());
                        }
                    }
                }
            }
        }
        if conc_candidates.is_empty() {
            conc_candidates = order
                .iter()
                .filter(|k| k.0 == attr.module && **k != abs_key)
                .cloned()
                .collect();
        }
        let conc_key = match conc_candidates.as_slice() {
            [one] => one.clone(),
            [] => {
                return Err(Error::at(
                    attr.span,
                    format!(
                        "E-MACHINE-NOT-FOUND: `#[refines({})]` on `{}.{}` has no machine in `{}` to be the concrete system",
                        attr.target, attr.module, attr.function, attr.module
                    ),
                ))
            }
            _ => {
                return Err(Error::at(
                    attr.span,
                    format!(
                        "E-MACHINE-AMBIGUOUS: `#[refines({})]` on `{}.{}` has {} machines in `{}` with the view's domain type; move the view beside the concrete machine it refines",
                        attr.target,
                        attr.module,
                        attr.function,
                        conc_candidates.len(),
                        attr.module
                    ),
                ))
            }
        };
        let report = self.check_refines_decl(
            &attr.module,
            &conc_key.1,
            &abs_key,
            &view_term,
            measure.as_ref(),
            attr.span,
            &attr.function,
            explored,
        )?;
        if report.passed && !explored[&conc_key].capped && !explored[&abs_key].capped {
            self.machine_contracts.entry(attr.module.clone()).or_default().push(crate::interface::ContractFact {
                name: attr.function.clone(),
                kind: "machine/Refines".to_string(),
                formula: format!("{}.{} refines {}.{} via {} (measure: {})",
                    conc_key.0, conc_key.1, abs_key.0, abs_key.1, attr.function, report.has_measure),
                assumptions: Vec::new(),
            });
        }
        if let Some(m) = explored.get_mut(&conc_key) {
            m.refines_reports.push(report);
        }
        Ok(())
    }

    /// Verify a stuttering simulation from the concrete machine named
    /// `concrete` to the abstract machine named `abs_name` through `view`:
    /// 1. `view :: ConcreteState -> AbstractState`
    /// 2. `view Concrete.init == Abstract.init`
    /// 3. Every reachable concrete step `c --[act]--> c'` either stutters
    ///    (`view c' == view c`) or simulates an enabled abstract step.
    /// 4. With a `measure`, every stuttering step strictly decreases it.
    /// 5. Without a `measure`, no fair concrete cycle stutters forever while
    ///    the abstract machine has an enabled action (safety refinement alone
    ///    does not preserve liveness).
    #[allow(clippy::too_many_arguments)]
    fn check_refines_decl(
        &mut self,
        module: &str,
        concrete: &str,
        abstract_key: &(String, String),
        view_term: &ast::Term,
        measure: Option<&ast::Term>,
        span: ast::Span,
        display_name: &str,
        explored: &HashMap<(String, String), ExploredMachine>,
    ) -> Result<MachineRefinesReport> {
        let conc = explored
            .get(&(module.to_string(), concrete.to_string()))
            .ok_or_else(|| {
                Error::at(
                    span,
                    format!("`#[refines]`: unknown concrete machine `{concrete}` in module `{module}`"),
                )
            })?;
        // `resolve_machine_target` has already disambiguated this name.
        // Verify the same graph the contract identifies.
        let abs = &explored[abstract_key];
        let abs_name = abstract_key.1.as_str();

        // `view :: ConcreteState -> AbstractState`.
        let view_ty = Ty::fun_eff(conc.state_ty.clone(), EffRow::pure(), abs.state_ty.clone());
        let mut env = Env::default();
        let view_ecore = self.check(&mut env, view_term, &view_ty).map_err(|e| {
            Error::at(
                view_term.span(),
                format!(
                    "`#[refines {abs_name}]` on `{module}.{display_name}`: the view must have type `{} -> {}`: {e}",
                    conc.state_ty, abs.state_ty
                ),
            )
        })?;
        let scx = self.fold_scx.clone().unwrap_or_default();
        let mut cx = StageCx::new(&scx);
        let view_prefix = format!("{module}.refines.{display_name}.view");
        let view_val = self.eval_checked_ecore(&mut cx, &view_prefix, view_ecore)?;

        // Optional stuttering measure `measure :: ConcreteState -> Nat`.
        let measure_val = if let Some(m_tm) = measure {
            let mut menv = Env::default();
            let refs = self.pending_refs.len();
            let (m_ecore, m_ty) = self.infer(&mut menv, m_tm)?;
            self.machine_refs.get_mut(module).unwrap().extend(self.pending_refs.drain(refs..));
            let m_ty = self.uni.zonk(&m_ty);
            let ok_ty = matches!(
                &m_ty,
                Ty::Fun(d, _, e, c)
                    if e.is_pure()
                        && crate::types::ty_eq(&self.uni.zonk(d), &conc.state_ty)
                        && matches!(self.uni.zonk(c), Ty::Nat | Ty::Int | Ty::Prim(_))
            );
            if !ok_ty {
                return Err(Error::at(
                    m_tm.span(),
                    crate::diagnostic!(
                        "`#[refines {abs_name}]`: `#[measure]` must be a pure function `{} -> Nat` (or `Int`), found `{}`",
                        conc.state_ty,
                        m_ty
                    ),
                ));
            }
            let measure_prefix = format!("{module}.refines.{display_name}.measure");
            Some(self.eval_checked_ecore(&mut cx, &measure_prefix, m_ecore)?)
        } else {
            None
        };

        // Project every reachable concrete state through the view.
        let mut projected_vals = Vec::with_capacity(conc.states.len());
        let mut projected_keys = Vec::with_capacity(conc.states.len());
        for s in &conc.states {
            let av = self.apply_value(&mut cx, view_val.clone(), vec![s.clone()])?;
            let ak = StateKey::from_value(&av)?.canonicalize_symmetry(&abs.sym_ctors);
            projected_vals.push(av);
            projected_keys.push(ak);
        }

        // 1. Init simulation.
        if projected_keys[0] != abs.keys[0] {
            return Err(Error::at(
                span,
                format!(
                    "refinement violation (`refines {} {}`): initial state mismatch: `view {}.init` is `{}`, but `{}.init` is `{}`",
                    concrete,
                    abs_name,
                    concrete,
                    format_mc_value(&projected_vals[0], &abs.record_fields),
                    abs_name,
                    format_mc_value(&abs.init_val, &abs.record_fields),
                ),
            ));
        }

        // 2. Stuttering-aware step simulation over every reachable step.
        let mut simulated_steps = 0usize;
        let mut stuttering_steps = 0usize;
        for u in 0..conc.states.len() {
            let a_u_key = &projected_keys[u];
            let a_u_idx = abs.index.get(a_u_key).copied();
            for &(_, ref lbl, v) in &conc.edges[u] {
                let a_v_key = &projected_keys[v];
                let explicit_allowed = match a_u_idx {
                    Some(au) => abs.edges[au].iter().any(|&(_, _, av)| &abs.keys[av] == a_v_key),
                    None => false,
                };
                if explicit_allowed {
                    simulated_steps += 1;
                } else if a_u_key == a_v_key {
                    stuttering_steps += 1;
                    if let Some(mfn) = &measure_val {
                        let r_u = self.apply_value(&mut cx, mfn.clone(), vec![conc.states[u].clone()])?;
                        let r_v = self.apply_value(&mut cx, mfn.clone(), vec![conc.states[v].clone()])?;
                        let (Some(nu), Some(nv)) = (value_num(&r_u), value_num(&r_v)) else {
                            return Err(Error::at(
                                span,
                                format!("refinement measure on `{concrete}` did not return a number"),
                            ));
                        };
                        if nv >= nu {
                            let trace = conc.trace_to(u).join("\n");
                            return Err(Error::at(
                                span,
                                format!(
                                    "refinement liveness violation (`refines {concrete} {abs_name}`): stuttering step `--[{lbl}]-->` did not decrease `measure` ({nu} -> {nv}), allowing infinite silent stuttering:\n{trace}"
                                ),
                            ));
                        }
                    }
                } else {
                    let trace = conc.trace_to(u).join("\n");
                    return Err(Error::at(
                        span,
                        format!(
                            "refinement violation (`refines {concrete} {abs_name}`): concrete transition `--[{lbl}]-->` maps `{}` -> `{}`, which is NOT an allowed transition of `{abs_name}`:\n{trace}\n  --[{lbl}]-->\n  Concrete next: {}",
                            format_mc_value(&projected_vals[u], &abs.record_fields),
                            format_mc_value(&projected_vals[v], &abs.record_fields),
                            format_mc_value(&conc.states[v], &conc.record_fields),
                        ),
                    ));
                }
            }
        }

        // 3. Liveness preservation: with no explicit measure, no fair concrete
        // cycle may stutter forever while the abstract machine has an action.
        if abs.has_liveness && measure_val.is_none() {
            let mut stutter_edges: Vec<Vec<(usize, String, usize)>> = vec![Vec::new(); conc.states.len()];
            let mut has_abs_enabled = vec![false; conc.states.len()];
            for u in 0..conc.states.len() {
                if let Some(&au) = abs.index.get(&projected_keys[u]) {
                    if !abs.edges[au].is_empty() {
                        has_abs_enabled[u] = true;
                    }
                }
                for &(act_idx, ref lbl, v) in &conc.edges[u] {
                    if projected_keys[u] == projected_keys[v] {
                        stutter_edges[u].push((act_idx, lbl.clone(), v));
                    }
                }
            }
            let sccs = tarjan_sccs(conc.states.len(), &stutter_edges, &has_abs_enabled);
            for scc in sccs {
                let in_scc: HashSet<usize> = scc.iter().copied().collect();
                let is_cycle = scc
                    .iter()
                    .any(|&u| stutter_edges[u].iter().any(|&(_, _, v)| in_scc.contains(&v)));
                if !is_cycle {
                    continue;
                }
                let mut taken_in_scc: HashSet<usize> = HashSet::new();
                let mut taken_inst_in_scc: HashSet<(usize, &str)> = HashSet::new();
                for &u in &scc {
                    for (act, lbl, v) in &stutter_edges[u] {
                        if in_scc.contains(v) {
                            taken_in_scc.insert(*act);
                            taken_inst_in_scc.insert((*act, lbl.as_str()));
                        }
                    }
                }
                let wf_ok = conc.fair.iter().all(|&a| {
                    taken_in_scc.contains(&a)
                        || !scc.iter().all(|&u| conc.action_enabled_at(u, a))
                });
                let sf_ok = conc.strong_fair.iter().all(|&a| {
                    taken_in_scc.contains(&a)
                        || !scc.iter().any(|&u| conc.action_enabled_at(u, a))
                });
                let wf_each_ok = if conc.fair_each.is_empty() {
                    true
                } else {
                    let first = scc[0];
                    !conc.edges[first].iter().any(|(act, lbl, _)| {
                        conc.fair_each.contains(act)
                            && !taken_inst_in_scc.contains(&(*act, lbl.as_str()))
                            && scc[1..].iter().all(|&u| conc.instance_enabled_at(u, *act, lbl))
                    })
                };
                let sf_each_ok = if conc.strong_fair_each.is_empty() {
                    true
                } else {
                    !scc.iter().any(|&u| {
                        conc.edges[u].iter().any(|(act, lbl, _)| {
                            conc.strong_fair_each.contains(act)
                                && !taken_inst_in_scc.contains(&(*act, lbl.as_str()))
                        })
                    })
                };
                if wf_ok && sf_ok && wf_each_ok && sf_each_ok {
                    let trace = conc.trace_to(scc[0]).join("\n");
                    return Err(Error::at(
                        span,
                        format!(
                            "refinement liveness violation (`refines {concrete} {abs_name}`): concrete machine has a fair infinite stuttering cycle while `{abs_name}` has enabled actions (add a decreasing `#[measure]` or strengthen fairness):\n{trace}"
                        ),
                    ));
                }
            }
        }

        let detail = format!(
            "model-checked stuttering simulation ({} states, {} simulated steps, {} stuttering steps{})",
            conc.states.len(),
            simulated_steps,
            stuttering_steps,
            if measure_val.is_some() { ", measure strictly decreasing" } else { "" }
        );
        self.temporal_rows.push(TemporalRow {
            definition: format!("{module}.{display_name}"),
            contract: format!("refines_{abs_name}"),
            kind: "refinement".to_string(),
            formula: format!("refines {concrete} {abs_name}"),
            result: detail.clone(),
            assumptions: Vec::new(),
        });
        Ok(MachineRefinesReport {
            concrete: conc.name.clone(),
            abstract_target: abs.name.clone(),
            has_measure: measure_val.is_some(),
            passed: true,
            detail,
            span,
        })
    }

    /// The fair-cycle lasso trace of a liveness counterexample.
    fn format_lasso_trace(
        &self,
        machine: &ExploredMachine,
        entry: usize,
        cycle: &[(String, usize)],
    ) -> String {
        let mut lines = machine.trace_to(entry);
        if cycle.is_empty() {
            lines.push("  (deadlock / stuttering forever at this state)".into());
        } else {
            lines.push("  --- fair cycle (repeats forever) ---".into());
            let mut prev = entry;
            for (lbl, next) in cycle {
                match format_state_diff(&machine.states[prev], &machine.states[*next], &machine.record_fields) {
                    Some(diff) => lines.push(format!("  --[{lbl}]-->  {diff}")),
                    None => lines.push(format!("  --[{lbl}]-->")),
                }
                lines.push(format!(
                    "  State: {}",
                    format_mc_value(&machine.states[*next], &machine.record_fields)
                ));
                prev = *next;
            }
        }
        lines.join("\n")
    }

    /// Check whether a type identity has an instance of `class_short` (e.g. `Ord`
    /// or `Finite`) anywhere in scope. Used to enforce soundness of automatic
    /// symmetry reduction: a symmetric nominal type must not expose a fixed
    /// ordering or deterministic enumeration order.
    fn type_has_class_instance(&self, class_short: &str, ty_identity: &str) -> bool {
        let short = ty_identity.rsplit('.').next().unwrap_or(ty_identity);
        for inst in &self.instance_list {
            let cls = inst.target.class.rsplit('.').next().unwrap_or(&inst.target.class);
            if cls != class_short {
                continue;
            }
            for arg in &inst.target.args {
                if let Ty::Adt(id, _) = arg {
                    let arg_short = id.rsplit('.').next().unwrap_or(id);
                    if id.as_str() == ty_identity || arg_short == short {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn type_has_ord_instance(&self, ty_identity: &str) -> bool {
        self.type_has_class_instance("Ord", ty_identity)
    }

    fn type_has_finite_instance(&self, ty_identity: &str) -> bool {
        self.type_has_class_instance("Finite", ty_identity)
    }

    /// Return the owning `Ty::Adt` identity of a constructor `ValueInfo`.
    fn ctor_parent_id(v: &ValueInfo) -> Option<String> {
        let mut cur = &v.scheme.ty;
        loop {
            match cur {
                Ty::Fun(_, _, _, res) | Ty::Pi { cod: res, .. } => cur = res,
                _ => break,
            }
        }
        match cur {
            Ty::Adt(parent_id, _) => Some(parent_id.to_string()),
            _ => None,
        }
    }

    /// Collect constructor names belonging to a type identity (for symmetry canonicalization).
    fn type_ctor_units(&self, ty_identity: &str) -> Vec<String> {
        let mut ctors: Vec<(usize, String)> = Vec::new();
        for vs in self.values.values() {
            for v in vs {
                if let ValueKind::Ctor { tag, .. } = &v.kind {
                    if Self::ctor_parent_id(v).as_deref() == Some(ty_identity) {
                        let unit = format!("{}.{}", v.module, v.name);
                        if !ctors.iter().any(|(_, u)| u == &unit) {
                            ctors.push((*tag, unit));
                        }
                    }
                }
            }
        }
        ctors.sort_by_key(|(tag, _)| *tag);
        ctors.into_iter().map(|(_, u)| u).collect()
    }

    /// Collect a map from record constructor unit/short name -> runtime field names
    /// for readable counterexample trace printing.
    fn collect_record_field_names(&self) -> HashMap<String, Vec<String>> {
        let mut out = HashMap::new();
        for vs in self.values.values() {
            for v in vs {
                if let ValueKind::Ctor {
                    field_binders,
                    field_erased,
                    ..
                } = &v.kind
                {
                    let runtime_names: Vec<String> = field_binders
                        .iter()
                        .zip(field_erased)
                        .filter(|(_, erased)| !**erased)
                        .map(|(n, _)| n.clone())
                        .collect();
                    if !runtime_names.is_empty() && runtime_names.iter().all(|n| !n.is_empty()) {
                        out.insert(format!("{}.{}", v.module, v.name), runtime_names.clone());
                        out.entry(v.name.clone()).or_insert(runtime_names);
                    }
                }
            }
        }
        out
    }

    /// Speculatively resolve `Data.Finite.enumerate :: List ty` via Cinch's own
    /// typeclass solver and evaluate the finite list at compile time.
    fn try_enumerate_via_finite_class(
        &mut self,
        cx: &mut StageCx,
        module: &str,
        ty: &Ty,
        span: ast::Span,
        max_domain: usize,
    ) -> Result<Option<Vec<(String, Value)>>> {
        let has_enum = self
            .lookup_value(Some(module), "enumerate")
            .or_else(|_| self.lookup_value(None, "enumerate"))
            .is_ok();
        if !has_enum {
            return Ok(None);
        }
        let list_ty = Ty::Adt(crate::known::LIST.into(), vec![ty.clone()]);
        let enum_term = ast::Term::App(
            Box::new(ast::Term::Var(ast::VarPath {
                quals: Vec::new(),
                name: ast::Name::new("enumerate", span),
            })),
            vec![ast::Term::Unit(span)],
            span,
        );
        let saved_wants = std::mem::take(&mut self.wants);
        let saved_idx = std::mem::take(&mut self.idx_pends);
        let mut env = Env::default();
        let checked = self.check(&mut env, &enum_term, &list_ty);
        let ec = match checked {
            Ok(ec) => ec,
            Err(_) => {
                self.wants = saved_wants;
                self.idx_pends = saved_idx;
                return Ok(None);
            }
        };
        let prefix = format!("{module}.machine.finite_enum");
        let eval_res = self.eval_checked_ecore(cx, &prefix, ec);
        self.wants = saved_wants;
        self.idx_pends = saved_idx;
        let list_val = match eval_res {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };
        let vals = Self::unpack_action_successors(&ActionResultKind::List, list_val)?;
        if vals.len() > max_domain {
            return Err(Error::at(
                span,
                crate::diagnostic!(
                    "temporal machine action parameter `{}` `Finite.enumerate` exceeds finite domain limit ({})",
                    ty, max_domain
                ),
            ));
        }
        let record_fields = self.collect_record_field_names();
        let mut out = Vec::with_capacity(vals.len());
        for v in vals {
            // Verify every enumerated domain value is inspectable/hashable data.
            StateKey::from_value(&v)?;
            let label = format_mc_value(&v, &record_fields);
            out.push((label, v));
        }
        Ok(Some(out))
    }

    /// Enumerate the finite domain of an action parameter type using Cinch's own type
    /// and refinement information (`Bool`, finite nullary ADT enums, `InRange lo hi Nat`,
    /// bounded refined integers, `Fin n`, `Option T`, finite tuples, or any type with
    /// an in-scope `Data.Finite.Finite` instance).
    fn enumerate_finite_domain(
        &mut self,
        cx: &mut StageCx,
        module: &str,
        ty: &Ty,
        span: ast::Span,
    ) -> Result<Vec<(String, Value)>> {
        let mut visiting = HashSet::new();
        self.enumerate_finite_domain_rec(cx, module, ty, span, &mut visiting)
    }

    #[crate::grows_stack]
    fn enumerate_finite_domain_rec(
        &mut self,
        cx: &mut StageCx,
        module: &str,
        ty: &Ty,
        span: ast::Span,
        visiting: &mut HashSet<String>,
    ) -> Result<Vec<(String, Value)>> {
        const MAX_DOMAIN: usize = 256;
        let ty = self.uni.zonk(ty);
        match &ty {
            Ty::Bool => Ok(vec![
                ("False".into(), Value::Bool(false)),
                ("True".into(), Value::Bool(true)),
            ]),
            Ty::Unit => Ok(vec![("()".into(), Value::Unit)]),
            Ty::Tuple(elems) => {
                let mut acc: Vec<(Vec<String>, Vec<Value>)> = vec![(Vec::new(), Vec::new())];
                for elem in elems {
                    let dom = self.enumerate_finite_domain_rec(cx, module, elem, span, visiting)?;
                    let mut next = Vec::new();
                    for (ls, vs) in &acc {
                        for (l, v) in &dom {
                            if next.len() >= MAX_DOMAIN {
                                return Err(Error::at(
                                    span,
                                    crate::diagnostic!(
                                        "temporal machine tuple action parameter `{}` exceeds finite domain limit ({})",
                                        ty, MAX_DOMAIN
                                    ),
                                ));
                            }
                            let mut ls2 = ls.clone();
                            ls2.push(l.clone());
                            let mut vs2 = vs.clone();
                            vs2.push(v.clone());
                            next.push((ls2, vs2));
                        }
                    }
                    acc = next;
                }
                Ok(acc
                    .into_iter()
                    .map(|(ls, vs)| {
                        (
                            format!("({})", ls.join(", ")),
                            Value::Adt {
                                ctor: "Tuple".into(),
                                tag: 0,
                                fields: vs,
                            },
                        )
                    })
                    .collect())
            }
            Ty::Adt(id, args) => {
                let short = id.rsplit('.').next().unwrap_or(id);
                // `Option T` when `T` is finite
                if short == "Option" && args.len() == 1 {
                    let inner = self.enumerate_finite_domain_rec(cx, module, &args[0], span, visiting)?;
                    if inner.len() + 1 > MAX_DOMAIN {
                        return Err(Error::at(
                            span,
                            crate::diagnostic!(
                                "temporal machine action parameter `{}` exceeds finite domain limit ({})",
                                ty, MAX_DOMAIN
                            ),
                        ));
                    }
                    let none_ctor = self
                        .values
                        .get("None")
                        .and_then(|vs| vs.first())
                        .map(|v| format!("{}.{}", v.module, v.name))
                        .unwrap_or_else(|| "data/core.None".into());
                    let some_ctor = self
                        .values
                        .get("Some")
                        .and_then(|vs| vs.first())
                        .map(|v| format!("{}.{}", v.module, v.name))
                        .unwrap_or_else(|| "data/core.Some".into());
                    let mut out = vec![(
                        "None".into(),
                        Value::Adt {
                            ctor: none_ctor,
                            tag: 0,
                            fields: Vec::new(),
                        },
                    )];
                    for (lbl, val) in inner {
                        out.push((
                            format!("Some {lbl}"),
                            Value::Adt {
                                ctor: some_ctor.clone(),
                                tag: 1,
                                fields: vec![val],
                            },
                        ));
                    }
                    return Ok(out);
                }
                // `Fin n` with concrete numeral `n`
                if short == "Fin" && args.len() == 1 {
                    if let Ty::Idx(it) = &args[0] {
                        if let ITerm::Num(d) = it.normalize() {
                            if let Ok(n) = d.parse::<i64>() {
                                if n >= 0 && (n as usize) <= MAX_DOMAIN {
                                    let fin_ctor = self
                                        .values
                                        .get("Fin")
                                        .and_then(|vs| vs.first())
                                        .map(|v| format!("{}.{}", v.module, v.name))
                                        .unwrap_or_else(|| "Fin".into());
                                    return Ok((0..n)
                                        .map(|i| {
                                            (
                                                i.to_string(),
                                                Value::Adt {
                                                    ctor: fin_ctor.clone(),
                                                    tag: 0,
                                                    fields: vec![Value::Big {
                                                        nat: true,
                                                        digits: i.to_string(),
                                                    }],
                                                },
                                            )
                                        })
                                        .collect());
                                }
                            }
                        }
                    }
                }
                // Refined integer types (`refined (lo <= x && x <= hi) Nat` / `InRange lo hi Nat`)
                if let Some(rv) = self.refine_view(&ty) {
                    if let Some(base) = rv.base {
                        if let Some((lo, hi, is_nat, is_word)) =
                            self.extract_finite_int_range(&base, &rv.pred, &rv.binder)
                        {
                            if hi >= lo && (hi - lo) <= (MAX_DOMAIN as i128) {
                                let mut vals = Vec::new();
                                for v in lo..=hi {
                                    let val = if is_word {
                                        Value::Word(v as i64)
                                    } else {
                                        Value::Big {
                                            nat: is_nat,
                                            digits: v.to_string(),
                                        }
                                    };
                                    vals.push((v.to_string(), val));
                                }
                                return Ok(vals);
                            }
                        }
                    }
                }
                if let Some(via_class) =
                    self.try_enumerate_via_finite_class(cx, module, &ty, span, MAX_DOMAIN)?
                {
                    return Ok(via_class);
                }
                // Structural finite ADT enumeration (nullary enums and finite payload ADTs,
                // cycle-guarded via `visiting`, without synthesizing `Finite` instances so
                // `symmetry` reduction invariants remain untouched).
                #[derive(Clone)]
                struct AdtCtorMeta {
                    tag: usize,
                    unit: String,
                    name: String,
                    field_tys: Vec<Ty>,
                    field_erased: Vec<bool>,
                    ty_params: Vec<String>,
                }
                let mut all_ctors: Vec<AdtCtorMeta> = Vec::new();
                let mut has_non_nullary = false;
                for vs in self.values.values() {
                    for v in vs {
                        if let ValueKind::Ctor {
                            tag,
                            runtime_arity,
                            field_tys,
                            field_erased,
                            ty_params,
                            ..
                        } = &v.kind
                        {
                            if Self::ctor_parent_id(v).as_deref() == Some(id.as_str()) {
                                let unit = format!("{}.{}", v.module, v.name);
                                if !all_ctors.iter().any(|c| c.unit == unit) {
                                    if *runtime_arity > 0 {
                                        has_non_nullary = true;
                                    }
                                    all_ctors.push(AdtCtorMeta {
                                        tag: *tag,
                                        unit,
                                        name: v.name.clone(),
                                        field_tys: field_tys.clone(),
                                        field_erased: field_erased.clone(),
                                        ty_params: ty_params.clone(),
                                    });
                                }
                            }
                        }
                    }
                }
                if !all_ctors.is_empty() && !has_non_nullary {
                    all_ctors.sort_by_key(|c| c.tag);
                    return Ok(all_ctors
                        .into_iter()
                        .map(|c| {
                            (
                                c.name,
                                Value::Adt {
                                    ctor: c.unit,
                                    tag: c.tag,
                                    fields: Vec::new(),
                                },
                            )
                        })
                        .collect());
                }
                if !all_ctors.is_empty() && visiting.insert(id.to_string()) {
                    all_ctors.sort_by_key(|c| c.tag);
                    let res = (|| -> Result<Vec<(String, Value)>> {
                        let mut out: Vec<(String, Value)> = Vec::new();
                        for c in all_ctors {
                            let subst_map: HashMap<String, Ty> = c
                                .ty_params
                                .iter()
                                .cloned()
                                .zip(args.iter().cloned())
                                .collect();
                            let mut field_domains: Vec<Vec<(String, Value)>> = Vec::new();
                            for (ft, &erased) in c.field_tys.iter().zip(c.field_erased.iter()) {
                                if erased {
                                    continue;
                                }
                                let sub_ft = Self::subst_ty(ft, &subst_map);
                                let dom = self.enumerate_finite_domain_rec(
                                    cx, module, &sub_ft, span, visiting,
                                )?;
                                field_domains.push(dom);
                            }
                            let mut acc: Vec<(Vec<String>, Vec<Value>)> =
                                vec![(Vec::new(), Vec::new())];
                            for dom in field_domains {
                                let mut next = Vec::new();
                                for (ls, vs) in &acc {
                                    for (l, v) in &dom {
                                        if out.len() + next.len() >= MAX_DOMAIN {
                                            return Err(Error::at(
                                                span,
                                                crate::diagnostic!(
                                                    "temporal machine action parameter `{}` exceeds finite domain limit ({})",
                                                    ty, MAX_DOMAIN
                                                ),
                                            ));
                                        }
                                        let mut ls2 = ls.clone();
                                        ls2.push(l.clone());
                                        let mut vs2 = vs.clone();
                                        vs2.push(v.clone());
                                        next.push((ls2, vs2));
                                    }
                                }
                                acc = next;
                            }
                            for (ls, vs) in acc {
                                if out.len() >= MAX_DOMAIN {
                                    return Err(Error::at(
                                        span,
                                        crate::diagnostic!(
                                            "temporal machine action parameter `{}` exceeds finite domain limit ({})",
                                            ty, MAX_DOMAIN
                                        ),
                                    ));
                                }
                                let lbl = if ls.is_empty() {
                                    c.name.clone()
                                } else {
                                    format!("{} {}", c.name, ls.join(" "))
                                };
                                out.push((
                                    lbl,
                                    Value::Adt {
                                        ctor: c.unit.clone(),
                                        tag: c.tag,
                                        fields: vs,
                                    },
                                ));
                            }
                        }
                        Ok(out)
                    })();
                    visiting.remove(id.as_str());
                    if let Ok(vals) = res {
                        return Ok(vals);
                    }
                }
                Err(Error::at(
                    span,
                    crate::diagnostic!(
                        "temporal machine action parameter type `{}` has no finite enumerable domain (use `Bool`, `Unit`, a finite enum `data`, `Fin n`, `Option T`, finite tuples, `InRange 0 2 Nat`, or implement `data/finite/Finite`)",
                        ty
                    ),
                ))
            }
            _ => {
                if let Some(via_class) =
                    self.try_enumerate_via_finite_class(cx, module, &ty, span, MAX_DOMAIN)?
                {
                    return Ok(via_class);
                }
                Err(Error::at(
                    span,
                    crate::diagnostic!(
                        "temporal machine action parameter type `{}` has no finite enumerable domain",
                        ty
                    ),
                ))
            }
        }
    }

    /// Extract `[lo, hi]` bounds from a refined integer type (`InRange lo hi Nat` or
    /// `refined (x >= 0 && x < 3) Nat`, etc.).
    fn extract_finite_int_range(
        &self,
        base: &Ty,
        pred: &PTerm,
        binder: &str,
    ) -> Option<(i128, i128, bool, bool)> {
        let (is_nat, is_word) = match base {
            Ty::Nat => (true, false),
            Ty::Int => (false, false),
            Ty::Prim(s) => (!s.is_signed(), true),
            _ => return None,
        };
        let mut lo: Option<i128> = if is_nat { Some(0) } else { None };
        let mut hi: Option<i128> = None;
        for atom in pred_conjuncts(pred) {
            if let PTerm::Cmp(cmp, l, r) = atom {
                let l = l.normalize();
                let r = r.normalize();
                match (&l, &r) {
                    (ITerm::Var(v), ITerm::Num(d)) if v.as_str() == binder => {
                        let k: i128 = d.parse().ok()?;
                        match cmp {
                            IdxCmp::Lt => hi = Some(hi.map_or(k - 1, |h| h.min(k - 1))),
                            IdxCmp::Le => hi = Some(hi.map_or(k, |h| h.min(k))),
                            IdxCmp::Gt => lo = Some(lo.map_or(k + 1, |l0| l0.max(k + 1))),
                            IdxCmp::Ge => lo = Some(lo.map_or(k, |l0| l0.max(k))),
                            IdxCmp::Eq => {
                                lo = Some(lo.map_or(k, |l0| l0.max(k)));
                                hi = Some(hi.map_or(k, |h| h.min(k)));
                            }
                            IdxCmp::Ne => {}
                        }
                    }
                    (ITerm::Num(d), ITerm::Var(v)) if v.as_str() == binder => {
                        let k: i128 = d.parse().ok()?;
                        match cmp {
                            IdxCmp::Lt => lo = Some(lo.map_or(k + 1, |l0| l0.max(k + 1))),
                            IdxCmp::Le => lo = Some(lo.map_or(k, |l0| l0.max(k))),
                            IdxCmp::Gt => hi = Some(hi.map_or(k - 1, |h| h.min(k - 1))),
                            IdxCmp::Ge => hi = Some(hi.map_or(k, |h| h.min(k))),
                            IdxCmp::Eq => {
                                lo = Some(lo.map_or(k, |l0| l0.max(k)));
                                hi = Some(hi.map_or(k, |h| h.min(k)));
                            }
                            IdxCmp::Ne => {}
                        }
                    }
                    _ => {}
                }
            }
        }
        Some((lo?, hi?, is_nat, is_word))
    }

    /// Extract successors from an action return value (`State`, `Option State`, or `List State`).
    fn unpack_action_successors(kind: &ActionResultKind, val: Value) -> Result<Vec<Value>> {
        match kind {
            ActionResultKind::Direct => Ok(vec![val]),
            ActionResultKind::Option => match val {
                Value::Adt { tag: 0, fields, .. } if fields.is_empty() => Ok(Vec::new()),
                Value::Adt { tag: 1, mut fields, .. } if fields.len() == 1 => Ok(vec![fields.remove(0)]),
                other => Err(Error::plain(format!(
                    "temporal machine action returned unexpected Option value: {}",
                    value_kind_name(&other)
                ))),
            },
            ActionResultKind::List => {
                let mut out = Vec::new();
                let mut cur = val;
                loop {
                    match cur {
                        Value::Adt { tag: 0, fields, .. } if fields.is_empty() => break,
                        Value::Adt { tag: 1, mut fields, .. } if fields.len() == 2 => {
                            let tail = fields.pop().unwrap();
                            let head = fields.pop().unwrap();
                            out.push(head);
                            cur = tail;
                        }
                        other => {
                            return Err(Error::plain(format!(
                                "temporal machine action returned unexpected List value: {}",
                                value_kind_name(&other)
                            )));
                        }
                    }
                }
                Ok(out)
            }
        }
    }

    /// Classify an action return type against the machine's `state_ty`.
    fn classify_action_result(&mut self, ret_ty: &Ty, state_ty: &Ty, span: ast::Span, name: &str) -> Result<ActionResultKind> {
        let ret = self.uni.zonk(ret_ty);
        if crate::types::ty_eq(&ret, state_ty) {
            return Ok(ActionResultKind::Direct);
        }
        if let Ty::Adt(id, args) = &ret {
            let short = id.rsplit('.').next().unwrap_or(id);
            if short == "Option" && args.len() == 1 && crate::types::ty_eq(&args[0], state_ty) {
                return Ok(ActionResultKind::Option);
            }
            if short == "List" && args.len() == 1 && crate::types::ty_eq(&args[0], state_ty) {
                return Ok(ActionResultKind::List);
            }
        }
        Err(Error::at(
            span,
            crate::diagnostic!(
                "machine action `{}` must return `{}`, `Option {}`, or `List {}`, found `{}`",
                name, state_ty, state_ty, state_ty, ret
            ),
        ))
    }

    /// Finalize an elaborated expression (solving deferred dictionaries, literals,
    /// index values, and hoisting lambdas into `cx.fns`) and evaluate it to a `Value`.
    fn eval_checked_ecore(&mut self, cx: &mut StageCx, prefix: &str, mut ec: ECore) -> Result<Value> {
        let sol = self.solve_wants()?;
        self.fill_evidence(&mut ec, &sol)?;
        let lits = self.resolved_literals()?;
        let idx_pends = std::mem::take(&mut self.idx_pends);
        let mut vals = Vec::with_capacity(idx_pends.len());
        for p in &idx_pends {
            vals.push(self.reify_index_value(&p.iterm, &p.scope, &p.carrier, p.span)?);
        }
        resolve_lit_words(&mut ec, &lits);
        resolve_idx_words(&mut ec, &vals);
        let mut hoisted = Vec::new();
        hoist_lambdas(&mut ec, prefix, self.hoist_counter(prefix), &mut hoisted);
        let own: HashSet<GlobalId> = hoisted.iter().map(|h| h.id.clone()).collect();
        let mut lcx = LowerCx::compile_time(self, &[], &own);
        for h in hoisted {
            let fndef = finalize_fn(
                h.id.clone(),
                h.params,
                h.body,
                None,
                None,
                crate::core::FnHints::default(),
                crate::core::FnMeta::default(),
                &mut lcx,
            )?;
            cx.fns.insert(h.id.0.to_string(), fndef);
        }
        let core = lower(&ec, &lcx);
        lcx.finish()?;
        for extra in lcx.extra_fns.borrow_mut().drain(..) {
            cx.fns.insert(extra.id.0.to_string(), extra);
        }
        self.eval_core(cx, &core, &mut Vec::new())
    }

    /// Elaborate, validate, and BFS-explore one `machine` declaration.
    fn check_and_explore_machine(&mut self, module: &str, decl: &ast::MachineDecl) -> Result<ExploredMachine> {
        let state_ty = self.conv_type(&decl.state, &[])?;
        let state_ty = self.uni.zonk(&state_ty);

        // Elaborate and evaluate `init :: state_ty`.
        let mut env = Env::default();
        let refs = self.pending_refs.len();
        let init_ecore = self.check(&mut env, &decl.init, &state_ty)?;
        self.machine_refs.entry(module.to_owned()).or_default().extend(self.pending_refs.drain(refs..));
        let scx = self.fold_scx.clone().unwrap_or_default();
        let mut cx = StageCx::new(&scx);
        let init_prefix = format!("{module}.machine.{}.init", decl.name.text);
        let init_val = self.eval_checked_ecore(&mut cx, &init_prefix, init_ecore).map_err(|e| {
            Error::at(
                decl.init.span(),
                format!("machine `{}`: failed to evaluate `init`: {e}", decl.name.text),
            )
        })?;

        // Validate optional `observe :: State -> Obs` (coalgebraic observation projection).
        if let Some(obs_tm) = &decl.observe {
            let obs_out = self.uni.fresh();
            let expected_obs = Ty::fun_eff(state_ty.clone(), EffRow::pure(), obs_out);
            let mut obs_env = Env::default();
            let refs = self.pending_refs.len();
            self.check(&mut obs_env, obs_tm, &expected_obs).map_err(|e| {
                Error::at(
                    obs_tm.span(),
                    format!("machine `{}`: `observe` must be a pure function `{state_ty} -> Obs`: {e}", decl.name.text),
                )
            })?;
            self.machine_refs.get_mut(module).unwrap().extend(self.pending_refs.drain(refs..));
        }

        // Validate symmetry types: sound by parametricity ONLY when no `Ord` instance exists.
        let mut sym_types: Vec<String> = Vec::new();
        let mut sym_ctors: HashMap<String, Vec<String>> = HashMap::new();
        for sym_path in &decl.symmetry {
            let tk = self.lookup_type_path(sym_path)?;
            if self.type_has_ord_instance(&tk.identity) {
                return Err(Error::at(
                    sym_path.span(),
                    format!(
                        "unsound symmetry reduction on `{}`: `{}` has an `Ord` instance, which breaks permutation symmetry (remove `Ord` or drop `{}` from `symmetry`)",
                        tk.identity, tk.identity, sym_path.parts().join("/")
                    ),
                ));
            }
            if self.type_has_finite_instance(&tk.identity) {
                return Err(Error::at(
                    sym_path.span(),
                    format!(
                        "unsound symmetry reduction on `{}`: `{}` has a `Finite` instance, which exposes a fixed enumeration order and breaks permutation symmetry (remove `Finite` or drop `{}` from `symmetry`)",
                        tk.identity, tk.identity, sym_path.parts().join("/")
                    ),
                ));
            }
            let ctors = self.type_ctor_units(&tk.identity);
            sym_types.push(sym_path.parts().join("/"));
            sym_ctors.insert(tk.identity.clone(), ctors);
        }

        // Validate and compile every action in `actions = [...]`.
        // Supports arbitrary finite prefix parameters `P1 -> ... -> Pk -> State -> Option State | List State | State`.
        let mut compiled_actions: Vec<CompiledAction> = Vec::new();
        for act_name in &decl.actions {
            let info = if act_name.resolved_binding().is_some() {
                self.resolve_var(&ast::VarPath { quals: Vec::new(), name: act_name.clone() }, act_name.span)
            } else {
                self.lookup_value(Some(module), &act_name.text).or_else(|_| self.lookup_value(None, &act_name.text))
            }.map_err(|_| {
                Error::at(
                    act_name.span,
                    format!("machine `{}`: unknown action `{}`", decl.name.text, act_name.text),
                )
            })?;
            let action_id = fn_id(&info.module, &info.name);
            if matches!(info.kind, ValueKind::TopFn) {
                self.machine_refs.get_mut(module).unwrap().push((info.module.clone(), info.name.clone()));
            }
            let (ty, _, _) = self.instantiate(&info.scheme);
            let ty = self.uni.zonk(&ty);
            let mut param_tys: Vec<Ty> = Vec::new();
            let mut cur_ty = ty.clone();
            while let Ty::Fun(dom, _, eff, cod) = cur_ty {
                if !eff.is_pure() {
                    return Err(Error::at(
                        act_name.span,
                        crate::diagnostic!(
                            "machine `{}`: action `{}` must be pure for model checking, found effect row `{}`",
                            decl.name.text, act_name.text, eff
                        ),
                    ));
                }
                param_tys.push(self.uni.zonk(&dom));
                cur_ty = self.uni.zonk(&cod);
            }
            let Some(last_param) = param_tys.pop() else {
                return Err(Error::at(
                    act_name.span,
                    crate::diagnostic!(
                        "machine `{}`: action `{}` must be a function over `{}`, found `{}`",
                        decl.name.text, act_name.text, state_ty, ty
                    ),
                ));
            };
            if !crate::types::ty_eq(&last_param, &state_ty) {
                return Err(Error::at(
                    act_name.span,
                    crate::diagnostic!(
                        "machine `{}`: action `{}` must take `{}` as its last argument, found `{}`",
                        decl.name.text, act_name.text, state_ty, last_param
                    ),
                ));
            }
            let mut arg_domains = Vec::with_capacity(param_tys.len());
            let mut total_combos = 1usize;
            for pty in &param_tys {
                let dom = self.enumerate_finite_domain(&mut cx, module, pty, act_name.span)?;
                total_combos = total_combos.saturating_mul(dom.len());
                if total_combos > 1024 {
                    return Err(Error::at(
                        act_name.span,
                        format!(
                            "machine `{}`: action `{}` parameter Cartesian product exceeds 1024 combinations per state",
                            decl.name.text, act_name.text
                        ),
                    ));
                }
                arg_domains.push(dom);
            }
            let result_kind = self.classify_action_result(&cur_ty, &state_ty, act_name.span, &act_name.text)?;

            // Compute static field footprint for POR analysis.
            self.ensure_fn(&mut cx, &action_id.0)?;
            let mut footprint = ActionFootprint::default();
            if let Some(fndef) = cx.fns.get(action_id.0.as_str()) {
                let state_param = fndef.params.len().checked_sub(1).map(LocalId);
                let state_ctor = match &state_ty {
                    Ty::Adt(id, _) => Some(id.as_str()),
                    _ => None,
                };
                let mut passthrough = HashMap::new();
                analyze_core_footprint(&fndef.body, state_param, state_ctor, &mut passthrough, &mut footprint);
            } else {
                footprint.opaque = true;
            }

            compiled_actions.push(CompiledAction {
                name: act_name.text.clone(),
                fn_id: action_id,
                arg_domains,
                result_kind,
                footprint,
            });
        }

        // Validate `fair`, `strong_fair`, `fair_each`, and `strong_fair_each` action lists.
        let mut fair = HashSet::new();
        for f in &decl.fair {
            let Some(idx) = compiled_actions.iter().position(|a| a.name == f.text) else {
                return Err(Error::at(
                    f.span,
                    format!(
                        "machine `{}`: `fair` names unknown action `{}` (not in `actions`)",
                        decl.name.text, f.text
                    ),
                ));
            };
            fair.insert(idx);
        }
        let mut strong_fair = HashSet::new();
        for f in &decl.strong_fair {
            let Some(idx) = compiled_actions.iter().position(|a| a.name == f.text) else {
                return Err(Error::at(
                    f.span,
                    format!(
                        "machine `{}`: `strong_fair` names unknown action `{}` (not in `actions`)",
                        decl.name.text, f.text
                    ),
                ));
            };
            strong_fair.insert(idx);
        }
        let mut fair_each = HashSet::new();
        for f in &decl.fair_each {
            let Some(idx) = compiled_actions.iter().position(|a| a.name == f.text) else {
                return Err(Error::at(
                    f.span,
                    format!(
                        "machine `{}`: `fair_each` names unknown action `{}` (not in `actions`)",
                        decl.name.text, f.text
                    ),
                ));
            };
            fair_each.insert(idx);
        }
        let mut strong_fair_each = HashSet::new();
        for f in &decl.strong_fair_each {
            let Some(idx) = compiled_actions.iter().position(|a| a.name == f.text) else {
                return Err(Error::at(
                    f.span,
                    format!(
                        "machine `{}`: `strong_fair_each` names unknown action `{}` (not in `actions`)",
                        decl.name.text, f.text
                    ),
                ));
            };
            strong_fair_each.insert(idx);
        }

        // Count independent action pairs discovered by static field-footprint analysis (POR).
        let mut por_independent_pairs = Vec::new();
        for i in 0..compiled_actions.len() {
            for j in (i + 1)..compiled_actions.len() {
                if compiled_actions[i].footprint.independent_of(&compiled_actions[j].footprint) {
                    por_independent_pairs.push((
                        compiled_actions[i].name.clone(),
                        compiled_actions[j].name.clone(),
                    ));
                }
            }
        }
        let por_commuting_pairs = por_independent_pairs.len();

        // BFS state-space exploration with symmetry canonicalization.
        let max_states = decl.max_states.unwrap_or(4096);
        let init_raw_key = StateKey::from_value(&init_val)?;
        let init_key = init_raw_key.canonicalize_symmetry(&sym_ctors);

        let mut states = vec![init_val.clone()];
        let mut keys = vec![init_key.clone()];
        let mut index = HashMap::from([(init_key, 0usize)]);
        let mut raw_seen = HashSet::from([init_raw_key]);
        let mut edges: Vec<Vec<(usize, String, usize)>> = vec![Vec::new()];
        let mut parent: Vec<Option<(usize, String)>> = vec![None];
        let mut queue = std::collections::VecDeque::from([0usize]);
        let mut symmetry_merged = 0usize;
        let mut capped = false;

        while let Some(u) = queue.pop_front() {
            let state_u = states[u].clone();
            let mut out_edges = Vec::new();
            for (act_idx, act) in compiled_actions.iter().enumerate() {
                let mut rows: Vec<(Vec<String>, Vec<Value>)> = vec![(Vec::new(), Vec::new())];
                for dom in &act.arg_domains {
                    let mut next = Vec::with_capacity(rows.len() * dom.len());
                    for (ls, vs) in &rows {
                        for (l, v) in dom {
                            let mut ls2 = ls.clone();
                            ls2.push(l.clone());
                            let mut vs2 = vs.clone();
                            vs2.push(v.clone());
                            next.push((ls2, vs2));
                        }
                    }
                    rows = next;
                }
                for (arg_labels, mut call_args) in rows {
                    let label = if arg_labels.is_empty() {
                        act.name.clone()
                    } else {
                        format!("{}({})", act.name, arg_labels.join(", "))
                    };
                    call_args.push(state_u.clone());
                    let res = self.eval_fn(&mut cx, &act.fn_id, call_args).map_err(|e| {
                        Error::at(
                            decl.span,
                            format!(
                                "machine `{}`: action `{label}` failed during exploration: {e}",
                                decl.name.text
                            ),
                        )
                    })?;
                    let succs = Self::unpack_action_successors(&act.result_kind, res)?;
                    for succ in succs {
                        let raw_key = StateKey::from_value(&succ)?;
                        let canon_key = raw_key.canonicalize_symmetry(&sym_ctors);
                        let is_new_raw = raw_seen.insert(raw_key);
                        let v = if let Some(&existing) = index.get(&canon_key) {
                            if is_new_raw && !sym_ctors.is_empty() {
                                symmetry_merged += 1;
                            }
                            existing
                        } else {
                            if states.len() >= max_states {
                                capped = true;
                                continue;
                            }
                            let new_idx = states.len();
                            states.push(succ);
                            keys.push(canon_key.clone());
                            index.insert(canon_key, new_idx);
                            edges.push(Vec::new());
                            parent.push(Some((u, label.clone())));
                            queue.push_back(new_idx);
                            new_idx
                        };
                        out_edges.push((act_idx, label.clone(), v));
                    }
                }
            }
            edges[u] = out_edges;
        }

        let record_fields = self.collect_record_field_names();
        Ok(ExploredMachine {
            module: module.to_string(),
            name: decl.name.text.clone(),
            span: decl.span,
            state_ty,
            max_states,
            init_val,
            actions: compiled_actions,
            fair,
            strong_fair,
            fair_each,
            strong_fair_each,
            sym_types,
            sym_ctors,
            states,
            keys,
            index,
            edges,
            parent,
            symmetry_merged,
            por_independent_pairs,
            por_commuting_pairs,
            capped,
            record_fields,
            has_liveness: false,
            contract_reports: Vec::new(),
            refines_reports: Vec::new(),
        })
    }

    /// Evaluate a predicate term `P :: State -> Bool` on every explored state of `machine`.
    fn eval_machine_predicate(
        &mut self,
        machine: &ExploredMachine,
        term: &ast::Term,
        contract_name: &str,
        owner: Option<&str>,
    ) -> Result<Vec<bool>> {
        let refs = self.pending_refs.len();
        let pred_ty = Ty::fun_eff(machine.state_ty.clone(), EffRow::pure(), Ty::Bool);
        let mut env = Env::default();
        let pred_ecore = self.check(&mut env, term, &pred_ty).map_err(|e| {
            Error::at(
                term.span(),
                format!(
                    "temporal contract `{contract_name}` on machine `{}`: predicate must have type `{} -> Bool`: {e}",
                    machine.name, machine.state_ty
                ),
            )
        })?;
        if let Some(module) = owner {
            // Includes `to` and `assume` expressions; use checked global
            // references, not the names of local lambda parameters.
            self.machine_refs.get_mut(module).unwrap().extend(self.pending_refs.drain(refs..));
        }
        let scx = self.fold_scx.clone().unwrap_or_default();
        let mut cx = StageCx::new(&scx);
        let pred_prefix = format!("{}.contract.{contract_name}", machine.module);
        let pred_val = self.eval_checked_ecore(&mut cx, &pred_prefix, pred_ecore)?;
        let mut results = Vec::with_capacity(machine.states.len());
        for s in &machine.states {
            let b = self.apply_value(&mut cx, pred_val.clone(), vec![s.clone()])?;
            match b {
                Value::Bool(flag) => results.push(flag),
                Value::Word(w) => results.push(w != 0),
                other => {
                    return Err(Error::at(
                        term.span(),
                        format!(
                            "temporal contract `{contract_name}`: predicate did not evaluate to Bool (got {})",
                            value_kind_name(&other)
                        ),
                    ));
                }
            }
        }
        Ok(results)
    }
}

/// Non-aborting model inspection across a multi-module program: explores every
/// declared `machine`, checks every `contract` and `refines` without stopping on
/// the first temporal violation, and returns all `MachineReport`s for CLI/REPL/LSP.
pub fn inspect_machines_multi(
    prelude: &[ast::Module],
    modules: &[ast::Module],
    scx: &StagingCx,
    target: &crate::core::TargetProfile,
) -> Result<Vec<MachineReport>> {
    let mut inspect_scx = scx.clone();
    inspect_scx.machine_inspect_only = true;
    let hashes = HashMap::new();
    let (_prog, _ifaces, report, _diags) =
        check_program_multi_full(prelude, modules, &hashes, &inspect_scx, &[], target)?;
    Ok(report.machines)
}

/// Evaluate a predicate expression (`\s -> ... :: State -> Bool`) over an explored
/// machine and return the shortest BFS trace from `init` to the first matching state.
pub fn trace_machine_where(
    prelude: &[ast::Module],
    modules: &[ast::Module],
    scx: &StagingCx,
    target: &crate::core::TargetProfile,
    machine_name: &str,
    pred_term: &ast::Term,
) -> Result<Option<(usize, String)>> {
    let mut trace_scx = scx.clone();
    trace_scx.machine_inspect_only = true;
    trace_scx.machine_trace_query = Some((machine_name.to_string(), pred_term.clone()));
    let hashes = HashMap::new();
    let (_prog, _ifaces, report, _diags) =
        check_program_multi_full(prelude, modules, &hashes, &trace_scx, &[], target)?;
    if !report
        .machines
        .iter()
        .any(|m| m.name == machine_name || format!("{}.{}", m.module, m.name) == machine_name)
    {
        return Err(Error::plain(format!("no machine named `{machine_name}`")));
    }
    Ok(report.machine_trace_result)
}
