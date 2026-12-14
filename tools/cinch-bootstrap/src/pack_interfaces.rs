//! Publish and read typed, memory-mappable CINCHPK4 interface packages
//! (1:1 port of tooling/pack_interfaces.py).
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use crate::json::{self, Json};

pub const STRUCTURED_ABI_MAGIC: &[u8; 8] = b"CINCHPK4";
pub const SEED_PACKAGE_MAGIC: &[u8; 8] = b"CINCHPK1";

pub fn is_packed_magic(data: &[u8]) -> bool {
    data.starts_with(STRUCTURED_ABI_MAGIC) || data.starts_with(SEED_PACKAGE_MAGIC)
}

const NULL: u32 = 0;
const FALSE: u32 = 1;
const TRUE: u32 = 2;
const NAT: u32 = 3;
const TEXT: u32 = 4;
const ARRAY: u32 = 5;
const OBJECT: u32 = 6;
const NEGATIVE: u32 = 8;
const BODY_ROOT: u32 = 9;

const FLAT_HEADER_SIZE: usize = 88;
const MISSING: u32 = 0xFFFF_FFFF;

const LOCAL: u32 = 0;
const NUMBER: u32 = 1;
const BOOL: u32 = 2;
const PRIMITIVE: u32 = 3;
const CALL: u32 = 4;
const LET: u32 = 5;
const IF: u32 = 6;

pub fn canonical(value: &Json) -> Vec<u8> {
    value.to_canonical().into_bytes()
}

fn push_words(out: &mut Vec<u8>, words: &[u32]) {
    for &w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, String> {
    if offset + 4 > data.len() {
        return Err("truncated or invalid packed value".into());
    }
    Ok(u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ]))
}

struct Arena {
    data: Vec<u8>,
    index: HashMap<Vec<u8>, (u32, u32)>,
}

impl Arena {
    fn new() -> Self {
        Self {
            data: Vec::new(),
            index: HashMap::new(),
        }
    }

    fn add(&mut self, value: &[u8]) -> (u32, u32) {
        if let Some(&row) = self.index.get(value) {
            return row;
        }
        let row = (self.data.len() as u32, value.len() as u32);
        self.data.extend_from_slice(value);
        self.index.insert(value.to_vec(), row);
        row
    }
}

struct StringArena {
    arena: Arena,
    ids: HashMap<String, u32>,
    order: Vec<String>,
}

impl StringArena {
    fn new() -> Self {
        Self {
            arena: Arena::new(),
            ids: HashMap::new(),
            order: Vec::new(),
        }
    }

    fn add(&mut self, value: &str) -> (u32, u32) {
        self.arena.add(value.as_bytes())
    }

    fn id(&mut self, value: &str) -> u32 {
        self.add(value);
        if let Some(&id) = self.ids.get(value) {
            return id;
        }
        let id = self.order.len() as u32;
        self.ids.insert(value.to_string(), id);
        self.order.push(value.to_string());
        id
    }

    fn encoded(&mut self) -> Vec<u8> {
        let mut table = Vec::new();
        push_words(&mut table, &[self.order.len() as u32]);
        let keys: Vec<String> = self.order.clone();
        for value in keys {
            let (off, len) = self.add(&value);
            push_words(&mut table, &[off, len]);
        }
        table.extend_from_slice(&self.arena.data);
        table
    }
}

fn collect_body_graphs<'a>(value: &'a Json, out: &mut Vec<&'a [Json]>) -> Result<(), String> {
    match value {
        Json::Object(map) => {
            for (k, child) in map {
                if k == "total_body" && !child.is_null() {
                    if child.get_i64("version") != Some(1) {
                        return Err("unsupported total-body graph".into());
                    }
                    let defs = child
                        .get("definitions")
                        .and_then(|v| v.as_array())
                        .ok_or_else(|| "unsupported total-body graph".to_string())?;
                    out.push(defs.as_slice());
                } else {
                    collect_body_graphs(child, out)?;
                }
            }
        }
        Json::Array(arr) => {
            for child in arr {
                collect_body_graphs(child, out)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn expected_body_fields(kind: &str) -> Option<&'static [&'static str]> {
    match kind {
        "local" => Some(&["node", "slot"]),
        "number" => Some(&["decimal", "node", "sort"]),
        "bool" => Some(&["node", "value"]),
        "primitive" => Some(&["arguments", "node", "operation"]),
        "call" => Some(&["arguments", "node", "target"]),
        "let" => Some(&["body", "node", "value"]),
        "if" => Some(&["condition", "no", "node", "yes"]),
        _ => None,
    }
}

struct BodyNodes<'a> {
    strings: &'a mut StringArena,
    definitions: &'a HashMap<String, u32>,
    nodes: Vec<u8>,
    operands: Vec<u8>,
    targets: Vec<Vec<u32>>,
}

impl<'a> BodyNodes<'a> {
    fn new(strings: &'a mut StringArena, definitions: &'a HashMap<String, u32>) -> Self {
        Self {
            strings,
            definitions,
            nodes: Vec::new(),
            operands: Vec::new(),
            targets: Vec::new(),
        }
    }

    fn append_operands(&mut self, entries: &[u32]) -> (u32, u32) {
        let first = (self.operands.len() / 4) as u32;
        push_words(&mut self.operands, entries);
        (first, entries.len() as u32)
    }

    fn append_node(&mut self, tag: u32, first: u32, second: u32, third: u32) -> u32 {
        let index = (self.nodes.len() / 16) as u32;
        push_words(&mut self.nodes, &[tag, first, second, third]);
        index
    }

    fn expression(
        &mut self,
        expr: &Json,
        targets: &mut BTreeSet<u32>,
    ) -> Result<u32, String> {
        let map = expr
            .as_object()
            .ok_or_else(|| "unsupported total-body fields for None".to_string())?;
        let kind = map.get("node").and_then(|v| v.as_str()).unwrap_or("");
        let Some(expected) = expected_body_fields(kind) else {
            return Err(format!("unsupported total-body fields for {kind:?}"));
        };
        if map.len() != expected.len() || !expected.iter().all(|k| map.contains_key(*k)) {
            return Err(format!("unsupported total-body fields for {kind:?}"));
        }
        match kind {
            "local" => {
                let slot = map["slot"]
                    .as_u64()
                    .ok_or_else(|| "invalid local slot".to_string())? as u32;
                Ok(self.append_node(LOCAL, slot, 0, 0))
            }
            "number" => {
                let sort = map["sort"].as_str().ok_or("invalid number sort")?;
                let decimal = map["decimal"].as_str().ok_or("invalid number decimal")?;
                let s_id = self.strings.id(sort);
                let d_id = self.strings.id(decimal);
                Ok(self.append_node(NUMBER, s_id, d_id, 0))
            }
            "bool" => {
                let val = map["value"]
                    .as_bool()
                    .ok_or_else(|| "total-body bool requires a boolean value".to_string())?;
                Ok(self.append_node(BOOL, if val { 1 } else { 0 }, 0, 0))
            }
            "primitive" | "call" => {
                let args = map["arguments"]
                    .as_array()
                    .ok_or("invalid arguments array")?;
                let mut operands = Vec::with_capacity(args.len());
                for arg in args {
                    operands.push(self.expression(arg, targets)?);
                }
                let (start, count) = self.append_operands(&operands);
                if kind == "call" {
                    let target_name = map["target"].as_str().ok_or("invalid call target")?;
                    let &target = self
                        .definitions
                        .get(target_name)
                        .ok_or_else(|| format!("missing call target {target_name:?}"))?;
                    targets.insert(target);
                    Ok(self.append_node(CALL, target, start, count))
                } else {
                    let op = map["operation"].as_str().ok_or("invalid primitive op")?;
                    let op_id = self.strings.id(op);
                    Ok(self.append_node(PRIMITIVE, op_id, start, count))
                }
            }
            "let" => {
                let value = self.expression(&map["value"], targets)?;
                let body = self.expression(&map["body"], targets)?;
                Ok(self.append_node(LET, value, body, 0))
            }
            "if" => {
                let condition = self.expression(&map["condition"], targets)?;
                let yes = self.expression(&map["yes"], targets)?;
                let no = self.expression(&map["no"], targets)?;
                Ok(self.append_node(IF, condition, yes, no))
            }
            _ => unreachable!(),
        }
    }

    fn definition(&mut self, def: &Json, edges: &mut Vec<u8>) -> Result<[u8; 32], String> {
        let map = def.as_object().ok_or("body definition must be object")?;
        let params = map
            .get("parameters")
            .and_then(|v| v.as_array())
            .ok_or("missing parameters")?;
        let mut param_ids = Vec::with_capacity(params.len());
        for p in params {
            let s = p.as_str().ok_or("parameter sort must be string")?;
            param_ids.push(self.strings.id(s));
        }
        let (start, count) = self.append_operands(&param_ids);
        let mut targets = BTreeSet::new();
        let root = self.expression(&map["body"], &mut targets)?;
        let first_target = (edges.len() / 4) as u32;
        let ordered: Vec<u32> = targets.into_iter().collect();
        let target_count = ordered.len() as u32;
        push_words(edges, &ordered);
        self.targets.push(ordered);
        let ident = map["identity"].as_str().ok_or("missing identity")?;
        let res = map["result"].as_str().ok_or("missing result")?;
        let ident_id = self.strings.id(ident);
        let res_id = self.strings.id(res);
        let mut buf = Vec::with_capacity(32);
        push_words(
            &mut buf,
            &[ident_id, res_id, start, count, root, first_target, target_count, 0],
        );
        Ok(buf.try_into().unwrap())
    }

    fn reference(&self, root: &str, graph: &Json) -> Result<[u8; 8], String> {
        let map = graph
            .as_object()
            .ok_or_else(|| format!("unsupported total-body graph for {root:?}"))?;
        if map.len() != 2
            || !map.contains_key("version")
            || !map.contains_key("definitions")
            || map["version"].as_i64() != Some(1)
        {
            return Err(format!("unsupported total-body graph for {root:?}"));
        }
        let Some(&root_id) = self.definitions.get(root) else {
            return Err(format!("missing total-body root {root:?}"));
        };
        let rows = map["definitions"]
            .as_array()
            .ok_or_else(|| format!("unsupported total-body graph for {root:?}"))?;
        let mut indices = Vec::with_capacity(rows.len());
        for row in rows {
            let id_name = row
                .get_str("identity")
                .ok_or_else(|| format!("missing definition identity for {root}"))?;
            let &idx = self
                .definitions
                .get(id_name)
                .ok_or_else(|| format!("unknown total-body definition {id_name:?}"))?;
            indices.push(idx);
        }
        for pair in indices.windows(2) {
            if pair[0] >= pair[1] {
                return Err(format!(
                    "unordered or duplicate total-body definitions for {root}"
                ));
            }
        }
        let selected: BTreeSet<u32> = indices.into_iter().collect();
        let mut pending = vec![root_id];
        let mut seen = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if seen.contains(&node) {
                continue;
            }
            if !selected.contains(&node) {
                return Err(format!("missing total-body dependency for {root}"));
            }
            seen.insert(node);
            pending.extend_from_slice(&self.targets[node as usize]);
        }
        if seen != selected {
            return Err(format!("unrelated total-body definition for {root}"));
        }
        let mut buf = Vec::with_capacity(8);
        push_words(&mut buf, &[BODY_ROOT, root_id]);
        Ok(buf.try_into().unwrap())
    }
}

fn encode_value(
    out: &mut Vec<u8>,
    value: &Json,
    strings: &mut StringArena,
    bodies: Option<&BodyNodes<'_>>,
) -> Result<(), String> {
    match value {
        Json::Null => push_words(out, &[NULL]),
        Json::Bool(b) => push_words(out, &[if *b { TRUE } else { FALSE }]),
        Json::Int(n) => {
            let neg = *n < 0;
            let mag = n.unsigned_abs();
            if mag >= (1u128 << 64) {
                return Err("integer exceeds the interface wire range".into());
            }
            let mag64 = mag as u64;
            push_words(
                out,
                &[
                    if neg { NEGATIVE } else { NAT },
                    (mag64 & 0xFFFF_FFFF) as u32,
                    (mag64 >> 32) as u32,
                ],
            );
        }
        Json::Str(s) => {
            let id = strings.id(s);
            push_words(out, &[TEXT, id]);
        }
        Json::Array(arr) => {
            push_words(out, &[ARRAY, arr.len() as u32]);
            for item in arr {
                encode_value(out, item, strings, bodies)?;
            }
        }
        Json::Object(map) => {
            push_words(out, &[OBJECT, map.len() as u32]);
            for (k, child) in map {
                let k_id = strings.id(k);
                push_words(out, &[k_id]);
                if let (Some(bn), true) = (bodies, k == "total_body" && !child.is_null()) {
                    let root = map
                        .get("symbol")
                        .or_else(|| map.get("implementation"))
                        .or_else(|| map.get("identity"))
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| "missing total_body root name".to_string())?;
                    out.extend_from_slice(&bn.reference(root, child)?);
                } else {
                    encode_value(out, child, strings, bodies)?;
                }
            }
        }
        Json::Float(_) => {
            return Err("unsupported structured contract value float".into());
        }
    }
    Ok(())
}

/// Encode `(module_name, iface_hash, Json)` rows and optional object ABI metadata into CINCHPK4 bytes.
pub fn pack(rows: &[(String, String, Json)], objects: Option<&Json>) -> Result<Vec<u8>, String> {
    let refs: Vec<(&str, &str, &Json)> = rows
        .iter()
        .map(|(n, d, doc)| (n.as_str(), d.as_str(), doc))
        .collect();
    pack_refs(&refs, objects)
}

pub fn pack_refs(rows: &[(&str, &str, &Json)], objects: Option<&Json>) -> Result<Vec<u8>, String> {
    let mut strings = StringArena::new();
    let mut contracts = Arena::new();
    let mut modules = Vec::new();
    let mut exports = Vec::new();
    let mut bodies_bytes = Vec::new();
    let mut edges = Vec::new();
    let mut definitions: BTreeMap<&str, &Json> = BTreeMap::new();
    let mut documents: HashMap<&str, &Json> = HashMap::with_capacity(rows.len());

    for &(name, _, doc) in rows {
        if !matches!(doc.get_i64("schema"), Some(10 | 12))
            || doc.get_str("module") != Some(name)
            || documents.contains_key(name)
        {
            return Err(format!("wrong schema or inconsistent module {name}"));
        }
        documents.insert(name, doc);
        let mut graphs = Vec::new();
        if let Some(exp) = doc.get("exports") {
            collect_body_graphs(exp, &mut graphs)?;
        }
        for graph in graphs {
            for body in graph {
                let identity = body
                    .get_str("identity")
                    .ok_or_else(|| "body definition missing identity".to_string())?;
                if let Some(&existing) = definitions.get(identity) {
                    if existing != body {
                        return Err(format!("conflicting bodies for {identity}"));
                    }
                } else {
                    definitions.insert(identity, body);
                }
            }
        }
    }

    let order: Vec<&str> = definitions.keys().copied().collect();
    let body_index: HashMap<String, u32> = order
        .iter()
        .enumerate()
        .map(|(i, &n)| (n.to_string(), i as u32))
        .collect();

    // Build BodyNodes using strings, then extract its tables before encoding contracts.
    let (nodes_buf, operands_buf, targets_vec) = {
        let mut bn = BodyNodes::new(&mut strings, &body_index);
        for &name in &order {
            let row = definitions[name];
            let map = row.as_object().ok_or_else(|| format!("unsupported body fields for {name}"))?;
            if map.len() != 4
                || !map.contains_key("identity")
                || !map.contains_key("parameters")
                || !map.contains_key("result")
                || !map.contains_key("body")
            {
                return Err(format!("unsupported body fields for {name}"));
            }
            let def_bytes = bn.definition(row, &mut edges)?;
            bodies_bytes.extend_from_slice(&def_bytes);
        }
        (bn.nodes, bn.operands, bn.targets)
    };

    let mut sorted_rows: Vec<(&str, &str, &Json)> = rows.to_vec();
    sorted_rows.sort_by(|a, b| a.0.cmp(b.0));
    let positions: HashMap<&str, u32> = sorted_rows
        .iter()
        .enumerate()
        .map(|(i, &(name, _, _))| (name, i as u32))
        .collect();
    let input_to_sorted: Vec<u32> = rows.iter().map(|&(name, _, _)| positions[name]).collect();

    // Re-create a lightweight BodyNodes reference checker for encode_value.
    // Note: encode_value needs mutable `strings` AND `bodies.reference(...)` which only reads `definitions` and `targets`.
    struct RefChecker<'a> {
        definitions: &'a HashMap<String, u32>,
        targets: &'a [Vec<u32>],
    }
    impl<'a> RefChecker<'a> {
        fn reference(&self, root: &str, graph: &Json) -> Result<[u8; 8], String> {
            let map = graph
                .as_object()
                .ok_or_else(|| format!("unsupported total-body graph for {root:?}"))?;
            if map.len() != 2
                || !map.contains_key("version")
                || !map.contains_key("definitions")
                || map["version"].as_i64() != Some(1)
            {
                return Err(format!("unsupported total-body graph for {root:?}"));
            }
            let Some(&root_id) = self.definitions.get(root) else {
                return Err(format!("missing total-body root {root:?}"));
            };
            let rows = map["definitions"]
                .as_array()
                .ok_or_else(|| format!("unsupported total-body graph for {root:?}"))?;
            let mut indices = Vec::with_capacity(rows.len());
            for row in rows {
                let id_name = row
                    .get_str("identity")
                    .ok_or_else(|| format!("missing definition identity for {root}"))?;
                let &idx = self
                    .definitions
                    .get(id_name)
                    .ok_or_else(|| format!("unknown total-body definition {id_name:?}"))?;
                indices.push(idx);
            }
            for pair in indices.windows(2) {
                if pair[0] >= pair[1] {
                    return Err(format!(
                        "unordered or duplicate total-body definitions for {root}"
                    ));
                }
            }
            let selected: BTreeSet<u32> = indices.into_iter().collect();
            let mut pending = vec![root_id];
            let mut seen = BTreeSet::new();
            while let Some(node) = pending.pop() {
                if seen.contains(&node) {
                    continue;
                }
                if !selected.contains(&node) {
                    return Err(format!("missing total-body dependency for {root}"));
                }
                seen.insert(node);
                pending.extend_from_slice(&self.targets[node as usize]);
            }
            if seen != selected {
                return Err(format!("unrelated total-body definition for {root}"));
            }
            let mut buf = Vec::with_capacity(8);
            push_words(&mut buf, &[BODY_ROOT, root_id]);
            Ok(buf.try_into().unwrap())
        }
    }

    fn encode_contract_value(
        out: &mut Vec<u8>,
        value: &Json,
        strings: &mut StringArena,
        bodies: &RefChecker<'_>,
    ) -> Result<(), String> {
        match value {
            Json::Null => push_words(out, &[NULL]),
            Json::Bool(b) => push_words(out, &[if *b { TRUE } else { FALSE }]),
            Json::Int(n) => {
                let neg = *n < 0;
                let mag = n.unsigned_abs();
                if mag >= (1u128 << 64) {
                    return Err("integer exceeds the interface wire range".into());
                }
                let mag64 = mag as u64;
                push_words(
                    out,
                    &[
                        if neg { NEGATIVE } else { NAT },
                        (mag64 & 0xFFFF_FFFF) as u32,
                        (mag64 >> 32) as u32,
                    ],
                );
            }
            Json::Str(s) => {
                let id = strings.id(s);
                push_words(out, &[TEXT, id]);
            }
            Json::Array(arr) => {
                push_words(out, &[ARRAY, arr.len() as u32]);
                for item in arr {
                    encode_contract_value(out, item, strings, bodies)?;
                }
            }
            Json::Object(map) => {
                push_words(out, &[OBJECT, map.len() as u32]);
                for (k, child) in map {
                    let k_id = strings.id(k);
                    push_words(out, &[k_id]);
                    if k == "total_body" && !child.is_null() {
                        let root = map
                            .get("symbol")
                            .or_else(|| map.get("implementation"))
                            .or_else(|| map.get("identity"))
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| "missing total_body root name".to_string())?;
                        out.extend_from_slice(&bodies.reference(root, child)?);
                    } else {
                        encode_contract_value(out, child, strings, bodies)?;
                    }
                }
            }
            Json::Float(_) => return Err("unsupported structured contract value float".into()),
        }
        Ok(())
    }

    let checker = RefChecker {
        definitions: &body_index,
        targets: &targets_vec,
    };

    for (i, &(name, digest, doc)) in sorted_rows.iter().enumerate() {
        let mut values: Vec<&Json> = doc
            .get("exports")
            .and_then(|e| e.get("values"))
            .and_then(|v| v.as_array())
            .ok_or_else(|| format!("missing exports.values in {name}"))?
            .iter()
            .collect();
        values.sort_by(|a, b| a.get_str("name").cmp(&b.get_str("name")));
        for pair in values.windows(2) {
            if pair[0].get_str("name") == pair[1].get_str("name") {
                return Err(format!("duplicate value export in {name}"));
            }
        }
        let mut encoded = Vec::new();
        encode_contract_value(&mut encoded, doc, &mut strings, &checker)?;
        let (c_off, c_len) = contracts.add(&encoded);
        let (n_off, n_len) = strings.add(name);
        let (d_off, d_len) = strings.add(digest);
        push_words(
            &mut modules,
            &[
                n_off,
                n_len,
                d_off,
                d_len,
                (exports.len() / 32) as u32,
                values.len() as u32,
                c_off,
                c_len,
                input_to_sorted[i],
            ],
        );
        for row in values {
            let v_name = row.get_str("name").ok_or("missing export name")?;
            let v_sym = row.get_str("symbol").ok_or("missing export symbol")?;
            let v_scheme = row.get_str("scheme").ok_or("missing export scheme")?;
            let v_arity = row.get_u64("arity").ok_or("missing export arity")? as u32;
            let root = if row.get("total_body").map_or(true, |v| v.is_null()) {
                MISSING
            } else {
                *body_index
                    .get(v_sym)
                    .ok_or_else(|| format!("missing body root for {v_sym}"))?
            };
            let (vn_o, vn_l) = strings.add(v_name);
            let (vs_o, vs_l) = strings.add(v_sym);
            let (vc_o, vc_l) = strings.add(v_scheme);
            push_words(
                &mut exports,
                &[vn_o, vn_l, vs_o, vs_l, vc_o, vc_l, v_arity, root],
            );
        }
    }

    let mut abi = Vec::new();
    if let Some(obj_meta) = objects {
        let obj_map = obj_meta
            .as_object()
            .ok_or("object metadata must be object")?;
        let mut metadata: BTreeMap<String, Json> = obj_map
            .iter()
            .filter(|(k, _)| k.as_str() != "interfaces")
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if let Some(embedded_val) = obj_map.get("interfaces") {
            let embedded = embedded_val
                .as_array()
                .ok_or("interfaces must be array")?;
            let manifest: HashMap<&str, &str> = rows
                .iter()
                .map(|&(n, d, _)| (n, d))
                .collect();
            let mut private = Vec::new();
            let mut refs = Vec::with_capacity(embedded.len());
            for item in embedded {
                let item_map = item.as_object().ok_or("interface entry must be object")?;
                let name = item_map
                    .get("module")
                    .and_then(|v| v.as_str())
                    .ok_or("interface entry missing module")?;
                if !manifest.contains_key(name) {
                    private.push(item.clone());
                } else {
                    let expected_hash = manifest[name];
                    let item_hash = item_map
                        .get("iface_hash")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let item_iface = item_map.get("interface");
                    if item_hash != expected_hash || item_iface != documents.get(name).copied() {
                        return Err(format!("object and interface disagree for {name}"));
                    }
                }
                let mut ref_row = BTreeMap::new();
                for (k, v) in item_map {
                    if k != "interface" {
                        ref_row.insert(k.clone(), v.clone());
                    }
                }
                refs.push(Json::Object(ref_row));
            }
            metadata.insert("interface_refs".into(), Json::Array(refs));
            if !private.is_empty() {
                metadata.insert("private_interfaces".into(), Json::Array(private));
            }
        }
        push_words(&mut abi, &[strings.order.len() as u32]);
        encode_value(&mut abi, &Json::Object(metadata), &mut strings, None)?;
    }

    let strings_encoded = strings.encoded();
    let payloads: [&[u8]; 9] = [
        &strings_encoded,
        &modules,
        &exports,
        &bodies_bytes,
        &edges,
        &nodes_buf,
        &operands_buf,
        &contracts.data,
        &abi,
    ];
    let mut offset = FLAT_HEADER_SIZE as u32;
    let mut sections = Vec::with_capacity(72);
    for payload in &payloads {
        push_words(&mut sections, &[offset, payload.len() as u32]);
        offset += payload.len() as u32;
    }
    let mut result = Vec::with_capacity(offset as usize);
    result.extend_from_slice(STRUCTURED_ABI_MAGIC);
    push_words(&mut result, &[offset, 4]);
    result.extend_from_slice(&sections);
    for payload in &payloads {
        result.extend_from_slice(payload);
    }
    Ok(result)
}

pub fn packed_sections(data: &[u8]) -> Result<[&[u8]; 9], String> {
    if data.len() < FLAT_HEADER_SIZE || !is_packed_magic(data) {
        return Err("invalid packed interface header".into());
    }
    let total_len = read_u32(data, 8)? as usize;
    let version = read_u32(data, 12)?;
    let valid_version = (&data[..8] == STRUCTURED_ABI_MAGIC && version == 4)
        || (&data[..8] == SEED_PACKAGE_MAGIC && version == 1);
    if total_len != data.len() || !valid_version {
        return Err("invalid packed interface length".into());
    }
    let mut sections: [&[u8]; 9] = [&[]; 9];
    let mut end = FLAT_HEADER_SIZE;
    for (i, slot) in sections.iter_mut().enumerate() {
        let at = 16 + i * 8;
        let start = read_u32(data, at)? as usize;
        let length = read_u32(data, at + 4)? as usize;
        if start != end || start + length > data.len() {
            return Err("invalid packed interface directory".into());
        }
        end = start + length;
        *slot = &data[start..end];
    }
    if end != data.len() {
        return Err("invalid packed interface directory".into());
    }
    Ok(sections)
}

pub fn packed_manifest(data: &[u8]) -> Result<Vec<(String, String)>, String> {
    let sections = packed_sections(data)?;
    let strings = sections[0];
    let modules = sections[1];
    if strings.len() < 4 || modules.len() % 36 != 0 {
        return Err("invalid packed module index".into());
    }
    let str_count = read_u32(strings, 0)? as usize;
    let text_at = 4 + 8 * str_count;
    if text_at > strings.len() {
        return Err("invalid packed string table".into());
    }
    let read_text = |start: usize, length: usize| -> Result<String, String> {
        let first = text_at
            .checked_add(start)
            .ok_or("invalid packed module string span")?;
        let end = first
            .checked_add(length)
            .ok_or("invalid packed module string span")?;
        if end > strings.len() {
            return Err("invalid packed module string span".into());
        }
        String::from_utf8(strings[first..end].to_vec())
            .map_err(|_| "invalid UTF-8 in packed string".to_string())
    };
    let count = modules.len() / 36;
    let mut rows = Vec::with_capacity(count);
    let mut seen = BTreeSet::new();
    for i in 0..count {
        let at = i * 36;
        let rank = read_u32(modules, at + 32)? as usize;
        if rank >= count || !seen.insert(rank) {
            return Err("invalid packed module rank".into());
        }
        let r_at = rank * 36;
        let name_at = read_u32(modules, r_at)? as usize;
        let name_len = read_u32(modules, r_at + 4)? as usize;
        let hash_at = read_u32(modules, r_at + 8)? as usize;
        let hash_len = read_u32(modules, r_at + 12)? as usize;
        rows.push((read_text(name_at, name_len)?, read_text(hash_at, hash_len)?));
    }
    Ok(rows)
}

pub struct PackedInterfaces<'a> {
    data: &'a [u8],
    modules: &'a [u8],
    bodies: &'a [u8],
    edges: &'a [u8],
    nodes: &'a [u8],
    operands: &'a [u8],
    contracts: &'a [u8],
    abi: &'a [u8],
    strings: Vec<String>,
    definitions_cache: Option<Vec<(Json, Vec<u32>)>>,
}

impl<'a> PackedInterfaces<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, String> {
        let [strings_sec, modules, _exports, bodies, edges, nodes, operands, contracts, abi] =
            packed_sections(data)?;
        if strings_sec.len() < 4 || (!abi.is_empty() && abi.len() < 4) {
            return Err("invalid packed string table or ABI".into());
        }
        let count = read_u32(strings_sec, 0)? as usize;
        let first = 4usize
            .checked_add(count.checked_mul(8).ok_or("invalid packed string table")?)
            .ok_or("invalid packed string table")?;
        if first > strings_sec.len() {
            return Err("invalid packed string table".into());
        }
        let mut strings = Vec::with_capacity(count);
        for i in 0..count {
            let start = read_u32(strings_sec, 4 + i * 8)? as usize;
            let len = read_u32(strings_sec, 8 + i * 8)? as usize;
            let slice = Self::span(strings_sec, first + start, len)?;
            let text = String::from_utf8(slice.to_vec())
                .map_err(|_| "invalid UTF-8 in packed string table".to_string())?;
            strings.push(text);
        }
        Ok(Self {
            data,
            modules,
            bodies,
            edges,
            nodes,
            operands,
            contracts,
            abi,
            strings,
            definitions_cache: None,
        })
    }

    fn span(data: &'a [u8], start: usize, size: usize) -> Result<&'a [u8], String> {
        let end = start.checked_add(size).ok_or("invalid packed value span")?;
        if end > data.len() {
            return Err("invalid packed value span".into());
        }
        Ok(&data[start..end])
    }

    fn words(data: &[u8], start: usize, count: usize) -> Result<Vec<u32>, String> {
        let byte_start = start.checked_mul(4).ok_or("invalid packed value span")?;
        let byte_len = count.checked_mul(4).ok_or("invalid packed value span")?;
        let end = byte_start
            .checked_add(byte_len)
            .ok_or("invalid packed value span")?;
        if end > data.len() {
            return Err("invalid packed value span".into());
        }
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            out.push(read_u32(data, byte_start + i * 4)?);
        }
        Ok(out)
    }

    fn str_at(&self, index: u32) -> Result<&str, String> {
        self.strings
            .get(index as usize)
            .map(String::as_str)
            .ok_or_else(|| "invalid packed text index".into())
    }

    fn ensure_definitions(&mut self) -> Result<&[(Json, Vec<u32>)], String> {
        if self.definitions_cache.is_some() {
            return Ok(self.definitions_cache.as_deref().unwrap());
        }
        if self.bodies.len() % 32 != 0 || self.nodes.len() % 16 != 0 {
            return Err("truncated or invalid packed value".into());
        }
        let body_count = self.bodies.len() / 32;
        let mut rows = Vec::with_capacity(body_count);
        let mut names = Vec::with_capacity(body_count);
        for i in 0..body_count {
            let off = i * 32;
            let row = [
                read_u32(self.bodies, off)?,
                read_u32(self.bodies, off + 4)?,
                read_u32(self.bodies, off + 8)?,
                read_u32(self.bodies, off + 12)?,
                read_u32(self.bodies, off + 16)?,
                read_u32(self.bodies, off + 20)?,
                read_u32(self.bodies, off + 24)?,
                read_u32(self.bodies, off + 28)?,
            ];
            names.push(self.str_at(row[0])?.to_string());
            rows.push(row);
        }

        let node_count = self.nodes.len() / 16;
        let mut expressions: Vec<Json> = Vec::with_capacity(node_count);
        for i in 0..node_count {
            let off = i * 16;
            let tag = read_u32(self.nodes, off)?;
            let a = read_u32(self.nodes, off + 4)?;
            let b = read_u32(self.nodes, off + 8)?;
            let c = read_u32(self.nodes, off + 12)?;
            let node = match tag {
                LOCAL => json::obj([("node", Json::Str("local".into())), ("slot", Json::Int(a as i128))]),
                NUMBER => json::obj([
                    ("node", Json::Str("number".into())),
                    ("sort", Json::Str(self.str_at(a)?.into())),
                    ("decimal", Json::Str(self.str_at(b)?.into())),
                ]),
                BOOL if a <= 1 => json::obj([
                    ("node", Json::Str("bool".into())),
                    ("value", Json::Bool(a != 0)),
                ]),
                PRIMITIVE | CALL => {
                    let arg_indices = Self::words(self.operands, b as usize, c as usize)?;
                    let mut args = Vec::with_capacity(arg_indices.len());
                    for idx in arg_indices {
                        let expr = expressions
                            .get(idx as usize)
                            .ok_or("truncated or invalid packed value")?;
                        args.push(expr.clone());
                    }
                    if tag == PRIMITIVE {
                        json::obj([
                            ("node", Json::Str("primitive".into())),
                            ("operation", Json::Str(self.str_at(a)?.into())),
                            ("arguments", Json::Array(args)),
                        ])
                    } else {
                        let target = names
                            .get(a as usize)
                            .ok_or("truncated or invalid packed value")?;
                        json::obj([
                            ("node", Json::Str("call".into())),
                            ("target", Json::Str(target.clone())),
                            ("arguments", Json::Array(args)),
                        ])
                    }
                }
                LET => {
                    let v = expressions
                        .get(a as usize)
                        .ok_or("truncated or invalid packed value")?
                        .clone();
                    let body = expressions
                        .get(b as usize)
                        .ok_or("truncated or invalid packed value")?
                        .clone();
                    json::obj([
                        ("node", Json::Str("let".into())),
                        ("value", v),
                        ("body", body),
                    ])
                }
                IF => {
                    let cond = expressions
                        .get(a as usize)
                        .ok_or("truncated or invalid packed value")?
                        .clone();
                    let yes = expressions
                        .get(b as usize)
                        .ok_or("truncated or invalid packed value")?
                        .clone();
                    let no = expressions
                        .get(c as usize)
                        .ok_or("truncated or invalid packed value")?
                        .clone();
                    json::obj([
                        ("node", Json::Str("if".into())),
                        ("condition", cond),
                        ("yes", yes),
                        ("no", no),
                    ])
                }
                _ => return Err("invalid packed body node".into()),
            };
            expressions.push(node);
        }

        let mut defs = Vec::with_capacity(body_count);
        for row in rows {
            let [name, sort, start, count, root, first, size, _] = row;
            let param_ids = Self::words(self.operands, start as usize, count as usize)?;
            let mut params = Vec::with_capacity(param_ids.len());
            for pid in param_ids {
                params.push(Json::Str(self.str_at(pid)?.into()));
            }
            let body_expr = expressions
                .get(root as usize)
                .ok_or("truncated or invalid packed value")?
                .clone();
            let def_json = json::obj([
                ("identity", Json::Str(self.str_at(name)?.into())),
                ("parameters", Json::Array(params)),
                ("result", Json::Str(self.str_at(sort)?.into())),
                ("body", body_expr),
            ]);
            let edge_list = Self::words(self.edges, first as usize, size as usize)?;
            defs.push((def_json, edge_list));
        }
        self.definitions_cache = Some(defs);
        Ok(self.definitions_cache.as_deref().unwrap())
    }

    fn body(&mut self, root: u32) -> Result<Json, String> {
        let defs = self.ensure_definitions()?;
        let mut pending = vec![root];
        let mut members = BTreeSet::new();
        while let Some(index) = pending.pop() {
            if members.insert(index) {
                let entry = defs
                    .get(index as usize)
                    .ok_or("truncated or invalid packed value")?;
                pending.extend_from_slice(&entry.1);
            }
        }
        let list: Vec<Json> = members
            .into_iter()
            .map(|i| defs[i as usize].0.clone())
            .collect();
        Ok(json::obj([
            ("version", Json::Int(1)),
            ("definitions", Json::Array(list)),
        ]))
    }

    fn decode_value(
        &mut self,
        data: &[u8],
        bodies: bool,
        string_count: usize,
    ) -> Result<Json, String> {
        let mut at = 0usize;
        let result = self.read_val(data, &mut at, 0, bodies, string_count)?;
        if at != data.len() {
            return Err("trailing packed value bytes".into());
        }
        Ok(result)
    }

    fn read_val(
        &mut self,
        data: &[u8],
        at: &mut usize,
        depth: usize,
        bodies: bool,
        string_count: usize,
    ) -> Result<Json, String> {
        if depth > 256 {
            return Err("packed value nesting limit exceeded".into());
        }
        let next_word = |at: &mut usize| -> Result<u32, String> {
            let v = read_u32(data, *at)?;
            *at += 4;
            Ok(v)
        };
        let tag = next_word(at)?;
        match tag {
            NULL => Ok(Json::Null),
            FALSE => Ok(Json::Bool(false)),
            TRUE => Ok(Json::Bool(true)),
            NAT | NEGATIVE => {
                let lo = next_word(at)? as u64;
                let hi = next_word(at)? as u64;
                let mag = (lo | (hi << 32)) as i128;
                Ok(Json::Int(if tag == NAT { mag } else { -mag }))
            }
            TEXT => {
                let idx = next_word(at)? as usize;
                if idx >= string_count {
                    return Err("invalid packed text index".into());
                }
                Ok(Json::Str(self.strings[idx].clone()))
            }
            BODY_ROOT if bodies => {
                let root = next_word(at)?;
                self.body(root)
            }
            ARRAY | OBJECT => {
                let count = next_word(at)? as usize;
                let per_item = if tag == OBJECT { 8 } else { 4 };
                if count.saturating_mul(per_item) > data.len() - *at {
                    return Err("invalid packed collection length".into());
                }
                if tag == ARRAY {
                    let mut items = Vec::with_capacity(count);
                    for _ in 0..count {
                        items.push(self.read_val(data, at, depth + 1, bodies, string_count)?);
                    }
                    Ok(Json::Array(items))
                } else {
                    let mut map = BTreeMap::new();
                    for _ in 0..count {
                        let idx = next_word(at)? as usize;
                        if idx >= string_count {
                            return Err("invalid packed text index".into());
                        }
                        let name = self.strings[idx].clone();
                        if map.contains_key(&name) {
                            return Err("duplicate packed object key".into());
                        }
                        let val = self.read_val(data, at, depth + 1, bodies, string_count)?;
                        map.insert(name, val);
                    }
                    Ok(Json::Object(map))
                }
            }
            _ => Err("invalid packed value tag".into()),
        }
    }

    pub fn documents(&mut self) -> Result<Vec<(String, String, Json)>, String> {
        let manifest = packed_manifest(self.data)?;
        if self.modules.len() % 36 != 0 {
            return Err("invalid packed module index".into());
        }
        let count = self.modules.len() / 36;
        let mut rows = Vec::with_capacity(count);
        for i in 0..count {
            let off = i * 36;
            rows.push([
                read_u32(self.modules, off + 24)? as usize,
                read_u32(self.modules, off + 28)? as usize,
                read_u32(self.modules, off + 32)? as usize,
            ]);
        }
        let string_count = if !self.abi.is_empty() {
            read_u32(self.abi, 0)? as usize
        } else {
            self.strings.len()
        };
        if string_count > self.strings.len() {
            return Err("invalid packed contract string boundary".into());
        }
        let mut documents = Vec::with_capacity(manifest.len());
        for ((name, identity), row) in manifest.into_iter().zip(rows.iter()) {
            let rank = row[2];
            let [start, size, _] = rows[rank];
            let slice = Self::span(self.contracts, start, size)?;
            let doc = self.decode_value(slice, true, string_count)?;
            documents.push((name, identity, doc));
        }
        Ok(documents)
    }

    pub fn metadata(&mut self) -> Result<Json, String> {
        if self.abi.is_empty() {
            return Err("packed interface package has no object ABI".into());
        }
        let string_count = self.strings.len();
        self.decode_value(&self.abi[4..], true, string_count)
    }

    pub fn full_metadata(&mut self) -> Result<Json, String> {
        let mut meta_val = self.metadata()?;
        let docs = self.documents()?;
        let meta = meta_val
            .as_object_mut()
            .ok_or("packed object ABI must be object")?;
        let mut doc_map: HashMap<(String, String), Json> = docs
            .into_iter()
            .map(|(n, id, doc)| ((n, id), doc))
            .collect();
        if let Some(priv_val) = meta.remove("private_interfaces") {
            let priv_arr = priv_val
                .as_array()
                .ok_or("private_interfaces must be array")?;
            for row in priv_arr {
                let m = row.get_str("module").ok_or("missing module")?.to_string();
                let h = row
                    .get_str("iface_hash")
                    .ok_or("missing iface_hash")?
                    .to_string();
                let iface = row.get("interface").ok_or("missing interface")?.clone();
                if doc_map.insert((m, h), iface).is_some() {
                    return Err("duplicate packed object interface".into());
                }
            }
        }
        let refs_val = meta
            .remove("interface_refs")
            .ok_or("missing interface_refs")?;
        let refs = refs_val
            .as_array()
            .ok_or("interface_refs must be array")?;
        let mut interfaces = Vec::with_capacity(refs.len());
        for row in refs {
            let mut row_map = row.as_object().ok_or("interface_ref must be object")?.clone();
            let m = row_map
                .get("module")
                .and_then(|v| v.as_str())
                .ok_or("missing module")?
                .to_string();
            let h = row_map
                .get("iface_hash")
                .and_then(|v| v.as_str())
                .ok_or("missing iface_hash")?
                .to_string();
            let iface = doc_map
                .get(&(m.clone(), h.clone()))
                .ok_or_else(|| format!("missing packed interface ({m}, {h})"))?
                .clone();
            row_map.insert("interface".into(), iface);
            interfaces.push(Json::Object(row_map));
        }
        meta.insert("interfaces".into(), Json::Array(interfaces));
        Ok(meta_val)
    }
}

pub fn read_manifest(path: &Path) -> Result<Vec<(String, String, Json)>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let manifest = json::parse(&text).map_err(|e| format!("parse {}: {e}", path.display()))?;
    if manifest.get_i64("schema") != Some(1) {
        return Err("unsupported interface manifest".into());
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let arr = manifest
        .get("interfaces")
        .and_then(|v| v.as_array())
        .ok_or("manifest missing interfaces")?;
    let mut rows = Vec::with_capacity(arr.len());
    for entry in arr {
        let items = entry.as_array().ok_or("manifest entry must be array")?;
        if items.len() != 3 {
            return Err("manifest entry must have 3 elements".into());
        }
        let name = items[0].as_str().ok_or("invalid module name")?.to_string();
        let digest = items[1].as_str().ok_or("invalid digest")?.to_string();
        let filename = items[2].as_str().ok_or("invalid filename")?;
        let file_path = parent.join(filename);
        let raw = fs::read_to_string(&file_path)
            .map_err(|e| format!("read {}: {e}", file_path.display()))?;
        let doc = json::parse(&raw).map_err(|e| format!("parse {}: {e}", file_path.display()))?;
        rows.push((name, digest, doc));
    }
    Ok(rows)
}

pub fn read_abi(config_path: &Path) -> Result<(PathBuf, Json), String> {
    let text =
        fs::read_to_string(config_path).map_err(|e| format!("read {}: {e}", config_path.display()))?;
    let config = json::parse(&text).map_err(|e| format!("parse {}: {e}", config_path.display()))?;
    let rel = config
        .get_str("metadata")
        .ok_or("objects config missing metadata")?;
    let parent = config_path.parent().unwrap_or_else(|| Path::new("."));
    let path = parent.join(rel);
    let data = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    if is_packed_magic(&data) {
        let meta = PackedInterfaces::parse(&data)?.metadata()?;
        Ok((path, meta))
    } else {
        let s = String::from_utf8(data).map_err(|_| "ABI metadata is not UTF-8".to_string())?;
        let meta = json::parse(&s).map_err(|e| format!("parse {}: {e}", path.display()))?;
        Ok((path, meta))
    }
}

/// Atomically publish a new inode so memory-mapping readers see either the old or new file.
pub fn publish(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    let pid = std::process::id();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name().and_then(|s| s.to_str()).unwrap_or("pkg"),
        pid,
        ts & 0xffff_ffff
    ));
    if let Err(e) = fs::write(&tmp, data) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("write {}: {e}", tmp.display()));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("rename {} -> {}: {e}", tmp.display(), path.display()));
    }
    Ok(())
}
