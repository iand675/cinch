//! Structural and dependency checks for self-produced schema 10 interfaces
//! (1:1 port of tooling/bootstrap_interfaces.py).
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use crate::json::{self, Json};

pub fn canonical(doc: &Json) -> String {
    doc.to_canonical()
}

pub fn content_hash(data: &[u8]) -> String {
    let mut result: u64 = 14695981039346656037;
    for &byte in data {
        result = (result ^ (byte as u64)).wrapping_mul(1099511628211);
    }
    result.to_string()
}

/// Mirror the seed's native declaration projection. Only direct body
/// rows disappear. Attributes remain attached to the contract they wrap.
fn contract_row(row: &mut Json, schema12: bool) -> bool {
    let Json::Array(fields) = row else { return true };
    if matches!(fields.first(), Some(Json::Str(tag)) if tag == "DFun" || (schema12 && tag == "DWorld")) {
        return false;
    }
    if !schema12 { return true; }
    let mut inner = fields;
    let bodies = loop {
        match inner.as_mut_slice() {
            [Json::Str(tag), _, Json::Array(child)] if tag == "DAttributed" => inner = child,
            [Json::Str(tag), _, _, _, Json::Array(bodies)] if tag == "DPrim" => break bodies,
            _ => return true,
        }
    };
    let checked = bodies.iter().all(|body| {
        let Json::Array(items) = body else { return false };
        matches!(items.as_slice(), [Json::Str(kind), _, _, Json::Bool(false), _, proof, _, _]
            if kind == "PrimBody" && !matches!(proof, Json::Null))
    });
    if checked {
        for body in bodies {
            if let Json::Array(items) = body { items[2] = Json::Null; }
        }
    }
    true
}

pub fn interface_hash(doc: &Json) -> Result<String, String> {
    let mut copy = doc
        .as_object()
        .ok_or("interface document must be an object")?
        .clone();
    copy.insert("compiler".into(), Json::Str(String::new()));
    copy.insert("source_hash".into(), Json::Str(String::new()));
    copy.insert("units".into(), Json::Array(Vec::new()));
    // The seed's schema-12 contract projection (design/interface-checking.md section
    // 6.1): provenance is representation, and a native table's function
    // bodies, their schemes, its unsupported list and source hash are its
    // implementation, covered by the body hash instead. Schema 10 blanks only
    // `compiler`, `source_hash` and `units`.
    let schema12 = matches!(copy.get("schema"), Some(Json::Int(12)));
    if schema12 {
        copy.remove("provenance");
        if let Some(Json::Object(summary)) = copy.get_mut("call_summary") {
            summary.retain(|key, _| key == "summary_digest");
        }
        if let Some(Json::Object(exports)) = copy.get_mut("exports") {
            exports.remove("typed_templates");
            exports.remove("prim_evidence");
            if let Some(Json::Object(layout)) = exports.get_mut("family_layout") {
                layout.remove("units");
            }
            if let Some(Json::Object(table)) = exports.get_mut("native_module") {
                for key in ["source_hash", "bindings", "unsupported"] {
                    table.remove(key);
                }
                if let Some(Json::Array(rows)) = table.get_mut("declarations") {
                    rows.retain_mut(|row| contract_row(row, schema12));
                }
            }
        }
    }
    Ok(content_hash(canonical(&Json::Object(copy)).as_bytes()))
}

#[test]
fn seed_contract_preserves_trust_but_not_checked_target_fragments() {
    let source = r#"{"schema":12,"call_summary":{"summary_digest":"digest","calls":["call"]},
        "exports":{"native_module":{"declarations":[["DWorld","make",0,null,"world body"],
        ["DAttributed",[],["DPrim","twice","type","spec",
        [["PrimBody","llvm","fragment",false,[],"proof",[],[]]]]]]}}}"#;
    let hash = |s: &str| interface_hash(&json::parse_unique(s).unwrap()).unwrap();
    let contract = hash(source);
    for (from, to) in [("world body", "new body"), ("fragment", "other"), ("\"call\"", "\"other\"")] {
        assert_eq!(contract, hash(&source.replace(from, to)));
    }
    for (from, to) in [("\"digest\"", "\"new\""), ("proof", "other"), ("spec", "different")] {
        assert_ne!(contract, hash(&source.replace(from, to)));
    }
    for assumed in [source.replace("false", "true"), source.replace("\"proof\"", "null")] {
        assert_ne!(hash(&assumed), hash(&assumed.replace("fragment", "other")));
    }
}

pub fn read_contract(path: &Path) -> Result<Json, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let doc = json::parse_unique(&text).map_err(|e| e.0)?;
    if !matches!(doc, Json::Object(_)) || canonical(&doc) != text {
        return Err("interface is not a canonical JSON object".into());
    }
    Ok(doc)
}

fn require_text<'a>(val: Option<&'a Json>) -> Result<&'a str, String> {
    match val {
        Some(Json::Str(s)) if !s.is_empty() => Ok(s.as_str()),
        _ => Err("missing nonempty contract text".into()),
    }
}

fn require_list<'a>(val: Option<&'a Json>) -> Result<&'a [Json], String> {
    match val {
        Some(Json::Array(arr)) => Ok(arr.as_slice()),
        _ => Err("missing contract list".into()),
    }
}

fn require_integer(val: Option<&Json>) -> Result<u64, String> {
    match val {
        Some(Json::Int(n)) if *n >= 0 => {
            u64::try_from(*n).map_err(|_| "invalid nonnegative contract integer".into())
        }
        _ => Err("invalid nonnegative contract integer".into()),
    }
}

fn check_parameters(row: &BTreeMap<String, Json>) -> Result<(), String> {
    let params = require_list(row.get("params"))?;
    let parameters = require_list(row.get("parameters"))?;
    let mut seen = BTreeSet::new();
    let mut param_names = Vec::with_capacity(params.len());
    for p in params {
        let name = p
            .as_str()
            .ok_or_else(|| "declaration parameter identities disagree".to_string())?;
        if !seen.insert(name) {
            return Err("declaration parameter identities disagree".into());
        }
        param_names.push(name);
    }
    if param_names.len() != parameters.len() {
        return Err("declaration parameter identities disagree".into());
    }
    for (expected_name, p) in param_names.into_iter().zip(parameters.iter()) {
        let p_map = p.as_object().ok_or("invalid parameter object")?;
        let name = require_text(p_map.get("name"))?;
        if name != expected_name {
            return Err("declaration parameter identities disagree".into());
        }
        require_text(p_map.get("kind"))?;
        if !matches!(p_map.get("implicit"), Some(Json::Bool(_))) {
            return Err("invalid declaration parameter visibility".into());
        }
    }
    Ok(())
}

fn check_resolved(row: &BTreeMap<String, Json>) -> Result<(), String> {
    let resolved = row
        .get("resolved")
        .ok_or_else(|| "missing resolved boundary".to_string())?;
    if resolved.is_null() {
        return Ok(());
    }
    let res_map = resolved.as_object().ok_or("invalid resolved object")?;
    require_text(res_map.get("scheme"))?;
    let mut names = BTreeSet::new();
    for nominal in require_list(res_map.get("nominals"))? {
        let n_map = nominal.as_object().ok_or("invalid nominal object")?;
        let identity = require_text(n_map.get("identity"))?;
        if !identity.contains('.') || !names.insert(identity) {
            return Err("duplicate or unowned defining nominal".into());
        }
        check_parameters(n_map)?;
        let kind = n_map.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        if !matches!(kind, "data" | "opaque" | "signature" | "refinement" | "effect") {
            return Err("unknown defining nominal category".into());
        }
        if kind == "data" {
            let owner = identity.rsplit_once('.').map(|(o, _)| o).unwrap_or("");
            let prefix = format!("{owner}.");
            for ctor in require_list(n_map.get("constructors"))? {
                let c_name = require_text(Some(ctor))?;
                if !c_name.starts_with(&prefix) {
                    return Err("constructor has another defining module".into());
                }
            }
        } else if !n_map.get("constructors").map_or(false, |v| v.is_null()) {
            return Err("abstract nominal has constructor identities".into());
        }
        if kind != "refinement" && !n_map.get("refinement").map_or(false, |v| v.is_null()) {
            return Err("unexpected defining refinement".into());
        }
    }
    require_list(res_map.get("measures"))?;
    Ok(())
}

fn check_law_syntax(syntax: &Json) -> Result<(), String> {
    let parts = require_list(Some(syntax))?;
    if parts.is_empty() {
        return Err("empty law syntax".into());
    }
    let tag = parts[0].as_str().unwrap_or("");
    let items = &parts[1..];
    match (tag, items.len()) {
        ("LawForall", 2) => {
            let binders = require_list(Some(&items[0]))?;
            if binders.is_empty() {
                return Err("empty law quantifier".into());
            }
            let mut names = BTreeSet::new();
            for binder in binders {
                let b = require_list(Some(binder))?;
                if b.len() != 3 {
                    return Err("invalid law binder".into());
                }
                let name = require_text(Some(&b[0]))?;
                if !names.insert(name) || !matches!(b[1], Json::Bool(_)) {
                    return Err("invalid law binder".into());
                }
                if !b[2].is_null() {
                    require_list(Some(&b[2]))?;
                }
            }
            check_law_syntax(&items[1])?;
        }
        ("LawUsing", 2) => {
            let bounds = require_list(Some(&items[0]))?;
            if bounds.is_empty() {
                return Err("empty law bounds".into());
            }
            let mut names = BTreeSet::new();
            for bound in bounds {
                let b = require_list(Some(bound))?;
                if b.len() != 2 {
                    return Err("invalid law bound".into());
                }
                let name = b[0].as_str().ok_or("invalid law bound")?;
                if !name.is_empty() && !names.insert(name.to_string()) {
                    return Err("duplicate law bound".into());
                }
                require_list(Some(&b[1]))?;
            }
            check_law_syntax(&items[1])?;
        }
        ("LawArrow", 3) => {
            if !items[0].is_null() {
                require_text(Some(&items[0]))?;
            }
            require_list(Some(&items[1]))?;
            check_law_syntax(&items[2])?;
        }
        ("LawEquation", 2) => {
            for op in items {
                require_list(Some(op))?;
            }
        }
        _ => return Err("invalid class law syntax".into()),
    }
    Ok(())
}

pub fn validate_contract(doc: &Json, runtime_abi: i64) -> Result<(), String> {
    let map = doc
        .as_object()
        .ok_or_else(|| "incomplete or unknown interface fields".to_string())?;
    let required: BTreeSet<&str> = [
        "schema",
        "runtime_abi",
        "language",
        "compiler",
        "module",
        "source_hash",
        "imports",
        "params",
        "exports",
        "abi",
        "assumptions",
        "assertions",
        "contracts",
        "laws",
        "units",
    ]
    .into_iter()
    .collect();
    let optional: BTreeSet<&str> = [
        "must_use",
        "upgrades",
        "prim_proofs",
        "dispatch",
        "meta_schemas",
        "meta_facts",
        "meta_rules",
        "open_variants",
        "call_summary",
        "sealed",
        "scc_hash",
        "provenance",
    ]
    .into_iter()
    .collect();
    for req in &required {
        if !map.contains_key(*req) {
            return Err("incomplete or unknown interface fields".into());
        }
    }
    if map.get("schema").and_then(|v| v.as_i64()) == Some(10)
        && (!map.contains_key("must_use") || !map.contains_key("upgrades"))
    {
        return Err("incomplete or unknown interface fields".into());
    }
    for key in map.keys() {
        if !required.contains(key.as_str()) && !optional.contains(key.as_str()) {
            return Err("incomplete or unknown interface fields".into());
        }
    }
    if let Some(proofs) = map.get("prim_proofs") {
        for proof in require_list(Some(proofs))? {
            let p_map = proof.as_object().ok_or("invalid prim_proofs entry")?;
            for pkey in ["name", "spec", "semantics_id", "tier"] {
                require_text(p_map.get(pkey))?;
            }
            for tcb_item in require_list(p_map.get("tcb"))? {
                require_text(Some(tcb_item))?;
            }
        }
    }
    if !matches!(map.get("schema").and_then(|v| v.as_i64()), Some(10 | 12)) {
        return Err("wrong interface schema".into());
    }
    if map.get("runtime_abi").and_then(|v| v.as_i64()) != Some(runtime_abi) {
        return Err("wrong runtime ABI".into());
    }
    if map.get("language").and_then(|v| v.as_str()) != Some("draft-0.2+amendments") {
        return Err("wrong language contract".into());
    }
    for key in ["compiler", "module", "source_hash"] {
        require_text(map.get(key))?;
    }
    let sh = map["source_hash"].as_str().unwrap();
    if !sh.bytes().all(|b| b.is_ascii_digit()) || sh.parse::<u64>().is_err() {
        return Err("invalid source identity".into());
    }
    for key in [
        "imports",
        "params",
        "assertions",
        "contracts",
        "laws",
        "units",
    ] {
        require_list(map.get(key))?;
    }
    for key in ["must_use", "upgrades"] {
        if let Some(val) = map.get(key) {
            require_list(Some(val))?;
        }
    }
    let assumptions = map["assumptions"]
        .as_object()
        .ok_or("assumptions must be object")?;
    for key in ["primitives", "foreign", "declared"] {
        require_list(assumptions.get(key))?;
    }
    let abi = map["abi"].as_object().ok_or("abi must be object")?;
    if abi.get("convention").and_then(|v| v.as_str()) != Some("uniform-word, curried apply stub") {
        return Err("wrong calling convention".into());
    }
    let abi_symbols = require_list(abi.get("symbols"))?;
    require_list(abi.get("layouts"))?;

    let exports = map["exports"]
        .as_object()
        .ok_or("exports must be object")?;
    for key in [
        "values",
        "types",
        "signatures",
        "instances",
        "fixities",
        "foreign",
    ] {
        require_list(exports.get(key))?;
    }

    let mut public = BTreeSet::new();
    let mut expected_symbols = Vec::new();
    for value in require_list(exports.get("values"))? {
        let v_map = value.as_object().ok_or("exported value must be object")?;
        let name = require_text(v_map.get("name"))?;
        let symbol = require_text(v_map.get("symbol"))?;
        require_text(v_map.get("scheme"))?;
        if !symbol.contains('.') || !public.insert(name.to_string()) {
            return Err("duplicate or unowned exported value".into());
        }
        let arity = require_integer(v_map.get("arity"))?;
        check_resolved(v_map)?;
        if !v_map.contains_key("total_body") {
            return Err("missing executable contract boundary".into());
        }
        if let Some(ordering) = v_map.get("keyed_ordering") {
            let ord_map = ordering
                .as_object()
                .ok_or("invalid keyed ordering value body")?;
            if ord_map.len() != 2
                || !ord_map.contains_key("less_slot")
                || !ord_map.contains_key("greater_slot")
                || !v_map["total_body"].is_null()
                || v_map["resolved"].is_null()
                || arity != 4
            {
                return Err("invalid keyed ordering value body".into());
            }
            let less = require_integer(ord_map.get("less_slot"))?;
            let greater = require_integer(ord_map.get("greater_slot"))?;
            if less == greater {
                return Err("keyed ordering body must read two distinct slots".into());
            }
        }
        expected_symbols.push(format!("{name}={symbol}"));
    }
    expected_symbols.sort();
    let expected_json: Vec<Json> = expected_symbols.into_iter().map(Json::Str).collect();
    if abi_symbols != expected_json.as_slice() {
        return Err("ABI symbol table disagrees with checked exports".into());
    }

    for decl in require_list(exports.get("types"))? {
        let d_map = decl.as_object().ok_or("exported type must be object")?;
        let name = require_text(d_map.get("name"))?;
        public.insert(name.to_string());
        let identity = require_text(d_map.get("identity"))?;
        if !identity.contains('.') {
            return Err("unowned exported type".into());
        }
        check_parameters(d_map)?;
        let labels = require_list(d_map.get("fields"))?;
        let kind = d_map.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        if !matches!(
            kind,
            "data" | "opaque" | "signature" | "record" | "codata" | "refinement" | "effect"
        ) {
            return Err("unknown exported type category".into());
        }
        if !d_map.contains_key("refinement") {
            return Err("missing refinement boundary".into());
        }
        let constructors = require_list(d_map.get("ctors"))?;
        let codata = kind == "codata";
        if codata
            && (constructors.len() != 1
                || constructors[0]
                    .get("resolved")
                    .map_or(true, |v| v.is_null()))
        {
            return Err("codata must publish its checked observation contract".into());
        }
        if matches!(kind, "record" | "codata") {
            let mut seen_labels = BTreeSet::new();
            for label in labels {
                let l = require_text(Some(label))?;
                if !seen_labels.insert(l) {
                    return Err("record field labels must be nonempty and unique".into());
                }
            }
        }
        for ctor in constructors {
            let c_map = ctor.as_object().ok_or("constructor must be object")?;
            let c_name = require_text(c_map.get("name"))?;
            let c_sym = require_text(c_map.get("symbol"))?;
            require_text(c_map.get("scheme"))?;
            let tag = require_integer(c_map.get("tag"))?;
            if !codata {
                public.insert(c_name.to_string());
            }
            let c_fields = require_list(c_map.get("fields"))?;
            let c_erased = require_list(c_map.get("erased"))?;
            if c_fields.len() != c_erased.len()
                || c_erased.iter().any(|f| !matches!(f, Json::Bool(_)))
            {
                return Err("constructor field/erasure contract disagrees".into());
            }
            if matches!(kind, "record" | "codata")
                && (c_sym != identity || tag != 0 || c_fields.len() != labels.len())
            {
                return Err("record labels disagree with its constructor contract".into());
            }
            check_resolved(c_map)?;
        }
    }

    for sig in require_list(exports.get("signatures"))? {
        let s_map = sig.as_object().ok_or("signature must be object")?;
        require_text(s_map.get("identity"))?;
        check_parameters(s_map)?;
        for exp in require_list(s_map.get("exports"))? {
            if let Some(s) = exp.as_str() {
                public.insert(s.to_string());
            }
        }
        let mut law_names = BTreeSet::new();
        for law in require_list(s_map.get("laws"))? {
            let l_map = law.as_object().ok_or("invalid law declaration")?;
            if l_map.len() != 2 || !l_map.contains_key("name") || !l_map.contains_key("syntax") {
                return Err("invalid law declaration".into());
            }
            let l_name = require_text(l_map.get("name"))?;
            if !law_names.insert(l_name) {
                return Err("duplicate law declaration".into());
            }
            if !l_map["syntax"].is_null() {
                check_law_syntax(&l_map["syntax"])?;
            }
        }
        let mut slots = BTreeSet::new();
        for method in require_list(s_map.get("methods"))? {
            let m_map = method.as_object().ok_or("method must be object")?;
            let req = ["name", "slot", "exports", "scheme", "resolved"];
            if !req.iter().all(|k| m_map.contains_key(*k))
                || m_map
                    .keys()
                    .any(|k| !req.contains(&k.as_str()) && k != "default")
            {
                return Err("unknown or missing method contract field".into());
            }
            require_text(m_map.get("name"))?;
            let scheme = require_text(m_map.get("scheme"))?;
            for exp in require_list(m_map.get("exports"))? {
                if let Some(s) = exp.as_str() {
                    public.insert(s.to_string());
                }
            }
            let slot = require_integer(m_map.get("slot"))?;
            if !slots.insert(slot) {
                return Err("duplicate signature slot".into());
            }
            check_resolved(m_map)?;
            if !m_map["resolved"].is_null() {
                let res_scheme = m_map["resolved"].get_str("scheme").unwrap_or("");
                if scheme != res_scheme {
                    return Err(
                        "class method spelling disagrees with its checked scheme".into(),
                    );
                }
            }
            if let Some(def) = m_map.get("default") {
                let clauses = require_list(Some(def))?;
                if clauses.is_empty() {
                    return Err("invalid class default clauses".into());
                }
                for clause in clauses {
                    let parts = require_list(Some(clause))?;
                    if parts.len() != 2 || parts.iter().any(|p| !matches!(p, Json::Array(_))) {
                        return Err("invalid class default clauses".into());
                    }
                }
            }
        }
    }

    for inst in require_list(exports.get("instances"))? {
        let i_map = inst.as_object().ok_or("instance must be object")?;
        for key in ["id", "class", "target"] {
            require_text(i_map.get(key))?;
        }
        for key in ["ctx", "methods", "method_contracts"] {
            require_list(i_map.get(key))?;
        }
        if !matches!(i_map.get("implicit"), Some(Json::Bool(_))) || !i_map.contains_key("resolved") {
            return Err("missing checked instance contract".into());
        }
        for method in require_list(i_map.get("method_contracts"))? {
            let m_map = method.as_object().ok_or("invalid conditional method")?;
            let checked = m_map
                .get("checked")
                .and_then(|v| v.as_object())
                .ok_or("missing checked conditional method")?;
            if checked.get("schema").and_then(|v| v.as_i64()) != Some(1) {
                return Err("missing checked conditional method".into());
            }
            let head = checked
                .get("head")
                .and_then(|v| v.as_object())
                .ok_or("missing conditional head")?;
            let implementation = checked
                .get("implementation")
                .and_then(|v| v.as_object())
                .ok_or("missing conditional implementation")?;
            for decl in [head, implementation] {
                check_resolved(decl)?;
                if decl.get("resolved").map_or(true, |v| v.is_null()) {
                    return Err("unresolved conditional method".into());
                }
            }
            require_text(implementation.get("identity"))?;
            if let Some(body) = implementation.get("body") {
                if !matches!(body, Json::Object(_)) {
                    return Err("invalid guarded body".into());
                }
            }
        }
        if let Some(mb) = i_map.get("method_bodies") {
            if require_list(Some(mb))?.is_empty() {
                return Err("empty method_bodies must be omitted".into());
            }
        }
    }

    let mut operators = BTreeSet::new();
    for fixity in require_list(exports.get("fixities"))? {
        let f_map = fixity.as_object().ok_or("invalid fixity")?;
        let op = require_text(f_map.get("op"))?;
        if !operators.insert(op) || !public.contains(op) {
            return Err("duplicate or nonpublic fixity".into());
        }
        let assoc = f_map.get("assoc").and_then(|v| v.as_str()).unwrap_or("");
        let prec = f_map.get("prec").and_then(|v| v.as_i64());
        if !matches!(assoc, "left" | "right" | "none")
            || !matches!(prec, Some(p) if (0..=9).contains(&p))
        {
            return Err("invalid fixity".into());
        }
    }

    Ok(())
}

pub fn verify_dependencies(
    documents: &BTreeMap<String, Json>,
    base: &BTreeMap<String, Json>,
) -> Result<(), String> {
    let mut available: HashMap<&str, &Json> = HashMap::new();
    for (k, v) in base {
        available.insert(k.as_str(), v);
    }
    for (k, v) in documents {
        available.insert(k.as_str(), v);
    }
    let mut identities: HashMap<&str, String> = HashMap::new();
    for (name, doc) in documents {
        let mut seen = BTreeSet::new();
        let imports = doc
            .get("imports")
            .and_then(|v| v.as_array())
            .ok_or("missing imports")?;
        for dep in imports {
            let owner = dep.get_str("module").ok_or("missing import module")?;
            if owner == name.as_str() || !seen.insert(owner) || !available.contains_key(owner) {
                return Err(format!(
                    "{name}: duplicate, missing or self dependency: {owner}"
                ));
            }
            if !identities.contains_key(owner) {
                identities.insert(owner, interface_hash(available[owner])?);
            }
            if dep.get_str("iface_hash") != Some(identities[owner].as_str()) {
                return Err(format!("{name}: stale dependency contract: {owner}"));
            }
        }
    }
    Ok(())
}
