//! Pure-Rust reader and writer for CINCHPK1 `.cpk` interface packages, matching `tooling/pack_interfaces.py`.
#![allow(dead_code)]

use serde_json::{Map, Number, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Write;
use std::path::Path;

const STRUCTURED_ABI_MAGIC: &[u8; 8] = b"CINCHPK1";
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

pub fn canonical(value: &Value) -> String {
    serde_json::to_string(value).expect("serialize canonical JSON")
}

fn push_words(out: &mut Vec<u8>, words: &[u32]) {
    for &w in words {
        out.extend_from_slice(&w.to_le_bytes());
    }
}

fn read_u32(data: &[u8], at: usize) -> Result<u32, String> {
    let slice = data
        .get(at..at + 4)
        .ok_or_else(|| "truncated packed u32".to_string())?;
    Ok(u32::from_le_bytes(slice.try_into().unwrap()))
}

fn read_span(data: &[u8], start: usize, len: usize) -> Result<&[u8], String> {
    let end = start
        .checked_add(len)
        .ok_or_else(|| "packed span overflow".to_string())?;
    data.get(start..end)
        .ok_or_else(|| "invalid packed value span".to_string())
}

fn read_words(data: &[u8], start_word: u32, count: u32) -> Result<Vec<u32>, String> {
    let start = (start_word as usize)
        .checked_mul(4)
        .ok_or_else(|| "word start overflow".to_string())?;
    let bytes = (count as usize)
        .checked_mul(4)
        .ok_or_else(|| "word count overflow".to_string())?;
    let slice = read_span(data, start, bytes)?;
    Ok(slice
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect())
}

fn packed_sections(data: &[u8]) -> Result<[&[u8]; 9], String> {
    if data.len() < FLAT_HEADER_SIZE || &data[..8] != STRUCTURED_ABI_MAGIC {
        return Err("invalid packed interface header".into());
    }
    let total_len = read_u32(data, 8)? as usize;
    let format = read_u32(data, 12)?;
    if total_len != data.len() || format != 1 {
        return Err("invalid packed interface length".into());
    }
    let mut sections: [&[u8]; 9] = [&[]; 9];
    let mut end = FLAT_HEADER_SIZE;
    for (i, slot) in sections.iter_mut().enumerate() {
        let start = read_u32(data, 16 + i * 8)? as usize;
        let len = read_u32(data, 20 + i * 8)? as usize;
        if start != end || start.checked_add(len).is_none_or(|e| e > data.len()) {
            return Err("invalid packed interface directory".into());
        }
        end = start + len;
        *slot = &data[start..end];
    }
    if end != data.len() {
        return Err("invalid packed interface directory".into());
    }
    Ok(sections)
}

pub struct PackedInterfaces<'a> {
    strings_sec: &'a [u8],
    modules: &'a [u8],
    bodies: &'a [u8],
    edges: &'a [u8],
    nodes: &'a [u8],
    operands: &'a [u8],
    contracts: &'a [u8],
    abi: &'a [u8],
    strings: Vec<String>,
}

impl<'a> PackedInterfaces<'a> {
    pub fn open(data: &'a [u8]) -> Result<Self, String> {
        let [strings_sec, modules, _exports, bodies, edges, nodes, operands, contracts, abi] =
            packed_sections(data)?;
        if strings_sec.len() < 4 || (!abi.is_empty() && abi.len() < 4) {
            return Err("invalid packed string table or ABI".into());
        }
        let count = read_u32(strings_sec, 0)? as usize;
        let first = 4usize
            .checked_add(count.checked_mul(8).ok_or("string table overflow")?)
            .ok_or("string table overflow")?;
        if first > strings_sec.len() {
            return Err("invalid packed string table".into());
        }
        let mut strings = Vec::with_capacity(count);
        for i in 0..count {
            let start = read_u32(strings_sec, 4 + i * 8)? as usize;
            let len = read_u32(strings_sec, 8 + i * 8)? as usize;
            let slice = read_span(strings_sec, first + start, len)?;
            let text = std::str::from_utf8(slice)
                .map_err(|_| "invalid UTF-8 in packed string table".to_string())?;
            strings.push(text.to_owned());
        }
        Ok(Self {
            strings_sec,
            modules,
            bodies,
            edges,
            nodes,
            operands,
            contracts,
            abi,
            strings,
        })
    }

    fn manifest(&self) -> Result<Vec<(String, String)>, String> {
        if self.strings_sec.len() < 4 || self.modules.len() % 36 != 0 {
            return Err("invalid packed module index".into());
        }
        let str_count = read_u32(self.strings_sec, 0)? as usize;
        let text_at = 4 + 8 * str_count;
        if text_at > self.strings_sec.len() {
            return Err("invalid packed string table".into());
        }
        let read_text = |start: u32, len: u32| -> Result<String, String> {
            let slice = read_span(self.strings_sec, text_at + start as usize, len as usize)?;
            std::str::from_utf8(slice)
                .map(str::to_owned)
                .map_err(|_| "invalid UTF-8 in module string".to_string())
        };
        let count = self.modules.len() / 36;
        let mut rows = Vec::with_capacity(count);
        let mut seen = BTreeSet::new();
        for i in 0..count {
            let rank = read_u32(self.modules, i * 36 + 32)? as usize;
            if rank >= count || !seen.insert(rank) {
                return Err("invalid packed module rank".into());
            }
            let base = rank * 36;
            let name_at = read_u32(self.modules, base)?;
            let name_len = read_u32(self.modules, base + 4)?;
            let hash_at = read_u32(self.modules, base + 8)?;
            let hash_len = read_u32(self.modules, base + 12)?;
            rows.push((read_text(name_at, name_len)?, read_text(hash_at, hash_len)?));
        }
        Ok(rows)
    }

    fn definitions(&self) -> Result<Vec<(Value, Vec<usize>)>, String> {
        if self.bodies.len() % 32 != 0 || self.nodes.len() % 16 != 0 {
            return Err("invalid packed body section size".into());
        }
        let body_count = self.bodies.len() / 32;
        let mut raw_rows = Vec::with_capacity(body_count);
        let mut names = Vec::with_capacity(body_count);
        for i in 0..body_count {
            let base = i * 32;
            let row = [
                read_u32(self.bodies, base)?,
                read_u32(self.bodies, base + 4)?,
                read_u32(self.bodies, base + 8)?,
                read_u32(self.bodies, base + 12)?,
                read_u32(self.bodies, base + 16)?,
                read_u32(self.bodies, base + 20)?,
                read_u32(self.bodies, base + 24)?,
                read_u32(self.bodies, base + 28)?,
            ];
            let name = self
                .strings
                .get(row[0] as usize)
                .ok_or("invalid body name index")?
                .clone();
            names.push(name);
            raw_rows.push(row);
        }
        let node_count = self.nodes.len() / 16;
        let mut expressions: Vec<Value> = Vec::with_capacity(node_count);
        for i in 0..node_count {
            let base = i * 16;
            let tag = read_u32(self.nodes, base)?;
            let a = read_u32(self.nodes, base + 4)?;
            let b = read_u32(self.nodes, base + 8)?;
            let c = read_u32(self.nodes, base + 12)?;
            let node = match tag {
                LOCAL => serde_json::json!({"node": "local", "slot": a}),
                NUMBER => serde_json::json!({
                    "node": "number",
                    "sort": self.strings.get(a as usize).ok_or("invalid number sort")?,
                    "decimal": self.strings.get(b as usize).ok_or("invalid number decimal")?,
                }),
                BOOL if a <= 1 => serde_json::json!({"node": "bool", "value": a != 0}),
                PRIMITIVE | CALL => {
                    let args: Vec<Value> = read_words(self.operands, b, c)?
                        .into_iter()
                        .map(|idx| {
                            expressions
                                .get(idx as usize)
                                .cloned()
                                .ok_or_else(|| "invalid operand expression index".to_string())
                        })
                        .collect::<Result<_, _>>()?;
                    if tag == PRIMITIVE {
                        serde_json::json!({
                            "node": "primitive",
                            "operation": self.strings.get(a as usize).ok_or("invalid primitive op")?,
                            "arguments": args,
                        })
                    } else {
                        serde_json::json!({
                            "node": "call",
                            "target": names.get(a as usize).ok_or("invalid call target")?,
                            "arguments": args,
                        })
                    }
                }
                LET => serde_json::json!({
                    "node": "let",
                    "value": expressions.get(a as usize).ok_or("invalid let value")?,
                    "body": expressions.get(b as usize).ok_or("invalid let body")?,
                }),
                IF => serde_json::json!({
                    "node": "if",
                    "condition": expressions.get(a as usize).ok_or("invalid if condition")?,
                    "yes": expressions.get(b as usize).ok_or("invalid if yes")?,
                    "no": expressions.get(c as usize).ok_or("invalid if no")?,
                }),
                _ => return Err("invalid packed body node".into()),
            };
            expressions.push(node);
        }
        let mut out = Vec::with_capacity(body_count);
        for row in raw_rows {
            let [name, sort, start, count, root, first, size, _] = row;
            let params: Vec<Value> = read_words(self.operands, start, count)?
                .into_iter()
                .map(|id| {
                    self.strings
                        .get(id as usize)
                        .map(|s| Value::String(s.clone()))
                        .ok_or_else(|| "invalid param sort index".to_string())
                })
                .collect::<Result<_, _>>()?;
            let edges: Vec<usize> = read_words(self.edges, first, size)?
                .into_iter()
                .map(|x| x as usize)
                .collect();
            let def = serde_json::json!({
                "identity": self.strings.get(name as usize).ok_or("invalid def identity")?,
                "parameters": params,
                "result": self.strings.get(sort as usize).ok_or("invalid def result")?,
                "body": expressions.get(root as usize).ok_or("invalid def root")?,
            });
            out.push((def, edges));
        }
        Ok(out)
    }

    fn decode_body(&self, defs: &[(Value, Vec<usize>)], root: usize) -> Result<Value, String> {
        let mut pending = vec![root];
        let mut members = BTreeSet::new();
        while let Some(idx) = pending.pop() {
            if idx >= defs.len() {
                return Err("invalid body root index".into());
            }
            if members.insert(idx) {
                pending.extend(defs[idx].1.iter().copied());
            }
        }
        let definitions: Vec<Value> = members.into_iter().map(|i| defs[i].0.clone()).collect();
        Ok(serde_json::json!({
            "version": 1,
            "definitions": definitions,
        }))
    }

    fn decode_value(
        &self,
        data: &[u8],
        defs: Option<&[(Value, Vec<usize>)]>,
        string_count: usize,
    ) -> Result<Value, String> {
        let mut at = 0usize;
        let result = self.read_value(data, &mut at, 0, defs, string_count)?;
        if at != data.len() {
            return Err("trailing packed value bytes".into());
        }
        Ok(result)
    }

    fn read_value(
        &self,
        data: &[u8],
        at: &mut usize,
        depth: usize,
        defs: Option<&[(Value, Vec<usize>)]>,
        string_count: usize,
    ) -> Result<Value, String> {
        if depth > 256 {
            return Err("packed value nesting limit exceeded".into());
        }
        let take_word = |at: &mut usize| -> Result<u32, String> {
            let w = read_u32(data, *at)?;
            *at += 4;
            Ok(w)
        };
        let tag = take_word(at)?;
        match tag {
            NULL => Ok(Value::Null),
            FALSE => Ok(Value::Bool(false)),
            TRUE => Ok(Value::Bool(true)),
            NAT => {
                let lo = take_word(at)? as u64;
                let hi = take_word(at)? as u64;
                Ok(Value::Number(Number::from(lo | (hi << 32))))
            }
            NEGATIVE => {
                let lo = take_word(at)? as u64;
                let hi = take_word(at)? as u64;
                let mag = lo | (hi << 32);
                let signed = (mag as i128).checked_neg().ok_or("negative overflow")?;
                let val = i64::try_from(signed).map_err(|_| "negative exceeds i64")?;
                Ok(Value::Number(Number::from(val)))
            }
            TEXT => {
                let idx = take_word(at)? as usize;
                if idx >= string_count {
                    return Err("invalid packed text index".into());
                }
                Ok(Value::String(self.strings[idx].clone()))
            }
            BODY_ROOT => {
                let defs = defs.ok_or("unexpected packed body root")?;
                let root = take_word(at)? as usize;
                self.decode_body(defs, root)
            }
            ARRAY => {
                let count = take_word(at)? as usize;
                if count.saturating_mul(4) > data.len() - *at {
                    return Err("invalid packed collection length".into());
                }
                let mut items = Vec::with_capacity(count);
                for _ in 0..count {
                    items.push(self.read_value(data, at, depth + 1, defs, string_count)?);
                }
                Ok(Value::Array(items))
            }
            OBJECT => {
                let count = take_word(at)? as usize;
                if count.saturating_mul(8) > data.len() - *at {
                    return Err("invalid packed collection length".into());
                }
                let mut obj = Map::new();
                for _ in 0..count {
                    let key_idx = take_word(at)? as usize;
                    if key_idx >= string_count {
                        return Err("invalid packed text index".into());
                    }
                    let key = self.strings[key_idx].clone();
                    if obj.contains_key(&key) {
                        return Err("duplicate packed object key".into());
                    }
                    let val = self.read_value(data, at, depth + 1, defs, string_count)?;
                    obj.insert(key, val);
                }
                Ok(Value::Object(obj))
            }
            _ => Err("invalid packed value tag".into()),
        }
    }

    pub fn documents(&self) -> Result<Vec<(String, String, Value)>, String> {
        let manifest = self.manifest()?;
        let defs = self.definitions()?;
        let count = self.modules.len() / 36;
        let mut rows = Vec::with_capacity(count);
        for i in 0..count {
            let base = i * 36;
            rows.push([
                read_u32(self.modules, base + 24)?,
                read_u32(self.modules, base + 28)?,
                read_u32(self.modules, base + 32)?,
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
            let target = &rows[row[2] as usize];
            let slice = read_span(self.contracts, target[0] as usize, target[1] as usize)?;
            let doc = self.decode_value(slice, Some(&defs), string_count)?;
            documents.push((name, identity, doc));
        }
        Ok(documents)
    }

    pub fn metadata(&self) -> Result<Value, String> {
        if self.abi.is_empty() {
            return Err("packed interface package has no object ABI".into());
        }
        self.decode_value(&self.abi[4..], None, self.strings.len())
    }

    pub fn full_metadata(&self) -> Result<Value, String> {
        let mut metadata = match self.metadata()? {
            Value::Object(map) => map,
            _ => return Err("packed metadata is not a JSON object".into()),
        };
        let mut docs: HashMap<(String, String), Value> = self
            .documents()?
            .into_iter()
            .map(|(name, id, doc)| ((name, id), doc))
            .collect();
        if let Some(Value::Array(private)) = metadata.remove("private_interfaces") {
            for row in private {
                let module = row["module"]
                    .as_str()
                    .ok_or("missing private interface module")?
                    .to_owned();
                let hash = row["iface_hash"]
                    .as_str()
                    .ok_or("missing private interface hash")?
                    .to_owned();
                if docs.contains_key(&(module.clone(), hash.clone())) {
                    return Err("duplicate packed object interface".into());
                }
                docs.insert((module, hash), row["interface"].clone());
            }
        }
        let refs = match metadata.remove("interface_refs") {
            Some(Value::Array(refs)) => refs,
            _ => return Err("missing interface_refs in packed metadata".into()),
        };
        let mut interfaces = Vec::with_capacity(refs.len());
        for row in refs {
            let mut obj = match row {
                Value::Object(m) => m,
                _ => return Err("interface_ref is not an object".into()),
            };
            let module = obj
                .get("module")
                .and_then(Value::as_str)
                .ok_or("missing ref module")?
                .to_owned();
            let hash = obj
                .get("iface_hash")
                .and_then(Value::as_str)
                .ok_or("missing ref iface_hash")?
                .to_owned();
            let doc = docs
                .get(&(module, hash))
                .ok_or("missing referenced interface document")?
                .clone();
            obj.insert("interface".into(), doc);
            interfaces.push(Value::Object(obj));
        }
        metadata.insert("interfaces".into(), Value::Array(interfaces));
        Ok(Value::Object(metadata))
    }
}

#[derive(Default)]
struct Arena {
    data: Vec<u8>,
    index: HashMap<Vec<u8>, (u32, u32)>,
}

impl Arena {
    fn add(&mut self, bytes: &[u8]) -> (u32, u32) {
        if let Some(&row) = self.index.get(bytes) {
            return row;
        }
        let row = (self.data.len() as u32, bytes.len() as u32);
        self.data.extend_from_slice(bytes);
        self.index.insert(bytes.to_vec(), row);
        row
    }
}

#[derive(Default)]
struct StringArena {
    arena: Arena,
    ids: HashMap<String, u32>,
    order: Vec<String>,
}

impl StringArena {
    fn add_str(&mut self, s: &str) -> (u32, u32) {
        self.arena.add(s.as_bytes())
    }

    fn id(&mut self, s: &str) -> u32 {
        self.arena.add(s.as_bytes());
        if let Some(&id) = self.ids.get(s) {
            return id;
        }
        let id = self.order.len() as u32;
        self.ids.insert(s.to_owned(), id);
        self.order.push(s.to_owned());
        id
    }

    fn encoded(&mut self) -> Vec<u8> {
        let mut table = Vec::new();
        push_words(&mut table, &[self.order.len() as u32]);
        let order = self.order.clone();
        for s in &order {
            let (start, len) = self.arena.add(s.as_bytes());
            push_words(&mut table, &[start, len]);
        }
        table.extend_from_slice(&self.arena.data);
        table
    }
}

fn collect_body_graphs<'a>(value: &'a Value, out: &mut Vec<&'a Vec<Value>>) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if k == "total_body" && !v.is_null() {
                    if v.get("version").and_then(Value::as_u64) != Some(1) {
                        return Err("unsupported total-body graph".into());
                    }
                    let defs = v
                        .get("definitions")
                        .and_then(Value::as_array)
                        .ok_or("missing total-body definitions")?;
                    out.push(defs);
                } else {
                    collect_body_graphs(v, out)?;
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_body_graphs(item, out)?;
            }
        }
        _ => {}
    }
    Ok(())
}

struct BodyNodes<'a> {
    strings: &'a mut StringArena,
    definitions: &'a HashMap<String, u32>,
    nodes: Vec<u8>,
    operands: Vec<u8>,
    targets: Vec<Vec<u32>>,
}

impl<'a> BodyNodes<'a> {
    fn append_operands(&mut self, entries: &[u32]) -> (u32, u32) {
        let first = (self.operands.len() / 4) as u32;
        push_words(&mut self.operands, entries);
        (first, entries.len() as u32)
    }

    fn append_node(&mut self, tag: u32, a: u32, b: u32, c: u32) -> u32 {
        let index = (self.nodes.len() / 16) as u32;
        push_words(&mut self.nodes, &[tag, a, b, c]);
        index
    }

    fn expression(&mut self, expr: &Value, targets: &mut BTreeSet<u32>) -> Result<u32, String> {
        let obj = expr.as_object().ok_or("total-body expression must be object")?;
        let kind = obj
            .get("node")
            .and_then(Value::as_str)
            .ok_or("missing total-body node kind")?;
        match kind {
            "local" => {
                let slot = obj["slot"].as_u64().ok_or("missing local slot")? as u32;
                Ok(self.append_node(LOCAL, slot, 0, 0))
            }
            "number" => {
                let sort = self.strings.id(obj["sort"].as_str().ok_or("missing sort")?);
                let dec = self
                    .strings
                    .id(obj["decimal"].as_str().ok_or("missing decimal")?);
                Ok(self.append_node(NUMBER, sort, dec, 0))
            }
            "bool" => {
                let val = obj["value"].as_bool().ok_or("total-body bool needs bool")?;
                Ok(self.append_node(BOOL, u32::from(val), 0, 0))
            }
            "primitive" | "call" => {
                let args_val = obj["arguments"].as_array().ok_or("missing arguments")?;
                let mut operands = Vec::with_capacity(args_val.len());
                for arg in args_val {
                    operands.push(self.expression(arg, targets)?);
                }
                let (start, count) = self.append_operands(&operands);
                if kind == "call" {
                    let target_name = obj["target"].as_str().ok_or("missing call target")?;
                    let target = *self
                        .definitions
                        .get(target_name)
                        .ok_or("unknown call target")?;
                    targets.insert(target);
                    Ok(self.append_node(CALL, target, start, count))
                } else {
                    let op = self
                        .strings
                        .id(obj["operation"].as_str().ok_or("missing operation")?);
                    Ok(self.append_node(PRIMITIVE, op, start, count))
                }
            }
            "let" => {
                let value = self.expression(&obj["value"], targets)?;
                let body = self.expression(&obj["body"], targets)?;
                Ok(self.append_node(LET, value, body, 0))
            }
            "if" => {
                let condition = self.expression(&obj["condition"], targets)?;
                let yes = self.expression(&obj["yes"], targets)?;
                let no = self.expression(&obj["no"], targets)?;
                Ok(self.append_node(IF, condition, yes, no))
            }
            _ => Err(format!("unsupported total-body node {kind}")),
        }
    }

    fn definition(&mut self, def: &Value, edges: &mut Vec<u8>) -> Result<[u32; 8], String> {
        let params: Vec<u32> = def["parameters"]
            .as_array()
            .ok_or("missing def parameters")?
            .iter()
            .map(|p| Ok(self.strings.id(p.as_str().ok_or("param must be string")?)))
            .collect::<Result<_, String>>()?;
        let (start, count) = self.append_operands(&params);
        let mut targets = BTreeSet::new();
        let root = self.expression(&def["body"], &mut targets)?;
        let first_target = (edges.len() / 4) as u32;
        let ordered: Vec<u32> = targets.into_iter().collect();
        push_words(edges, &ordered);
        let target_len = ordered.len() as u32;
        self.targets.push(ordered);
        let id = self
            .strings
            .id(def["identity"].as_str().ok_or("missing def identity")?);
        let res = self
            .strings
            .id(def["result"].as_str().ok_or("missing def result")?);
        Ok([id, res, start, count, root, first_target, target_len, 0])
    }

    fn reference(&self, root: &str, graph: &Value) -> Result<[u32; 2], String> {
        let root_id = *self
            .definitions
            .get(root)
            .ok_or_else(|| format!("missing total-body root {root}"))?;
        let rows = graph["definitions"]
            .as_array()
            .ok_or("missing total-body definitions")?;
        let mut selected = BTreeSet::new();
        let mut prev: Option<u32> = None;
        for row in rows {
            let id = *self
                .definitions
                .get(row["identity"].as_str().ok_or("missing row identity")?)
                .ok_or("unknown row identity")?;
            if prev.is_some_and(|p| p >= id) {
                return Err(format!("unordered or duplicate total-body definitions for {root}"));
            }
            prev = Some(id);
            selected.insert(id);
        }
        let mut pending = vec![root_id];
        let mut seen = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if !seen.insert(node) {
                continue;
            }
            if !selected.contains(&node) {
                return Err(format!("missing total-body dependency for {root}"));
            }
            pending.extend(self.targets[node as usize].iter().copied());
        }
        if seen != selected {
            return Err(format!("unrelated total-body definition for {root}"));
        }
        Ok([BODY_ROOT, root_id])
    }
}

fn encode_value(
    out: &mut Vec<u8>,
    value: &Value,
    strings: &mut StringArena,
    bodies: Option<&BodyNodes<'_>>,
) -> Result<(), String> {
    match value {
        Value::Null => push_words(out, &[NULL]),
        Value::Bool(b) => push_words(out, &[if *b { TRUE } else { FALSE }]),
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                push_words(out, &[NAT, (u & 0xFFFF_FFFF) as u32, (u >> 32) as u32]);
            } else if let Some(i) = n.as_i64() {
                let mag = i.unsigned_abs();
                push_words(
                    out,
                    &[
                        if i < 0 { NEGATIVE } else { NAT },
                        (mag & 0xFFFF_FFFF) as u32,
                        (mag >> 32) as u32,
                    ],
                );
            } else {
                return Err("unsupported non-integer JSON number in packed contract".into());
            }
        }
        Value::String(s) => {
            let id = strings.id(s);
            push_words(out, &[TEXT, id]);
        }
        Value::Array(items) => {
            push_words(out, &[ARRAY, items.len() as u32]);
            for item in items {
                encode_value(out, item, strings, bodies)?;
            }
        }
        Value::Object(map) => {
            push_words(out, &[OBJECT, map.len() as u32]);
            for (k, child) in map {
                let key_id = strings.id(k);
                push_words(out, &[key_id]);
                if let Some(body_nodes) = bodies {
                    if k == "total_body" && !child.is_null() {
                        let root = map
                            .get("symbol")
                            .or_else(|| map.get("implementation"))
                            .or_else(|| map.get("identity"))
                            .and_then(Value::as_str)
                            .ok_or("missing total_body root key")?;
                        let pair = body_nodes.reference(root, child)?;
                        push_words(out, &pair);
                        continue;
                    }
                }
                encode_value(out, child, strings, bodies)?;
            }
        }
    }
    Ok(())
}

pub fn pack(rows: &[(String, String, Value)], objects: Option<&Value>) -> Result<Vec<u8>, String> {
    let mut strings = StringArena::default();
    let mut contracts = Arena::default();
    let mut modules = Vec::new();
    let mut exports = Vec::new();
    let mut bodies = Vec::new();
    let mut edges = Vec::new();
    let mut definitions: BTreeMap<String, Value> = BTreeMap::new();
    let mut documents: HashMap<String, Value> = HashMap::new();

    for (name, _, doc) in rows {
        if doc.get("schema").and_then(Value::as_u64) != Some(10)
            || doc.get("module").and_then(Value::as_str) != Some(name.as_str())
            || documents.contains_key(name)
        {
            return Err(format!("wrong schema or inconsistent module {name}"));
        }
        let mut graphs = Vec::new();
        collect_body_graphs(&doc["exports"], &mut graphs)?;
        for graph in graphs {
            for body in graph {
                let id = body["identity"]
                    .as_str()
                    .ok_or("missing body identity")?
                    .to_owned();
                if let Some(prev) = definitions.get(&id) {
                    if prev != body {
                        return Err(format!("conflicting bodies for {id}"));
                    }
                } else {
                    definitions.insert(id, body.clone());
                }
            }
        }
        documents.insert(name.clone(), doc.clone());
    }

    let order: Vec<String> = definitions.keys().cloned().collect();
    let body_index: HashMap<String, u32> = order
        .iter()
        .enumerate()
        .map(|(i, name)| (name.clone(), i as u32))
        .collect();

    let (nodes_sec, operands_sec, targets_vec) = {
        let mut bn = BodyNodes {
            strings: &mut strings,
            definitions: &body_index,
            nodes: Vec::new(),
            operands: Vec::new(),
            targets: Vec::new(),
        };
        for name in &order {
            let def_words = bn.definition(&definitions[name], &mut edges)?;
            push_words(&mut bodies, &def_words);
        }
        (bn.nodes, bn.operands, bn.targets)
    };

    let mut sorted_rows: Vec<&(String, String, Value)> = rows.iter().collect();
    sorted_rows.sort_by(|a, b| a.0.cmp(&b.0));
    let positions: HashMap<&str, u32> = sorted_rows
        .iter()
        .enumerate()
        .map(|(i, (name, _, _))| (name.as_str(), i as u32))
        .collect();
    let input_to_sorted: Vec<u32> = rows
        .iter()
        .map(|(name, _, _)| positions[name.as_str()])
        .collect();

    let body_lookup = BodyNodes {
        strings: &mut StringArena::default(),
        definitions: &body_index,
        nodes: Vec::new(),
        operands: Vec::new(),
        targets: targets_vec,
    };

    for (i, (name, digest, _)) in sorted_rows.iter().enumerate() {
        let doc = &documents[name];
        let mut values: Vec<&Value> = doc["exports"]["values"]
            .as_array()
            .ok_or("missing exports.values")?
            .iter()
            .collect();
        values.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        let mut encoded = Vec::new();
        encode_value(&mut encoded, doc, &mut strings, Some(&body_lookup))?;
        let span = contracts.add(&encoded);
        let name_span = strings.add_str(name);
        let digest_span = strings.add_str(digest);
        push_words(
            &mut modules,
            &[
                name_span.0,
                name_span.1,
                digest_span.0,
                digest_span.1,
                (exports.len() / 32) as u32,
                values.len() as u32,
                span.0,
                span.1,
                input_to_sorted[i],
            ],
        );
        for row in values {
            let sym = row["symbol"].as_str().ok_or("missing value symbol")?;
            let root = if !row["total_body"].is_null() {
                body_index[sym]
            } else {
                MISSING
            };
            let r_name = strings.add_str(row["name"].as_str().ok_or("missing value name")?);
            let r_sym = strings.add_str(sym);
            let r_scheme = strings.add_str(row["scheme"].as_str().ok_or("missing value scheme")?);
            let arity = row["arity"].as_u64().ok_or("missing value arity")? as u32;
            push_words(
                &mut exports,
                &[
                    r_name.0, r_name.1, r_sym.0, r_sym.1, r_scheme.0, r_scheme.1, arity, root,
                ],
            );
        }
    }

    let mut abi = Vec::new();
    if let Some(objects_val) = objects {
        let mut metadata = objects_val
            .as_object()
            .ok_or("objects metadata must be object")?
            .clone();
        if let Some(Value::Array(embedded)) = metadata.remove("interfaces") {
            let manifest: HashMap<&str, &str> = rows
                .iter()
                .map(|(n, d, _)| (n.as_str(), d.as_str()))
                .collect();
            let mut private = Vec::new();
            let mut refs = Vec::with_capacity(embedded.len());
            for item in embedded {
                let mut obj = item.as_object().ok_or("embedded interface not object")?.clone();
                let name = obj["module"].as_str().ok_or("missing module")?.to_owned();
                let hash = obj["iface_hash"].as_str().ok_or("missing iface_hash")?.to_owned();
                if let Some(&want_hash) = manifest.get(name.as_str()) {
                    if want_hash != hash || documents[&name] != obj["interface"] {
                        return Err(format!("object and interface disagree for {name}"));
                    }
                } else {
                    private.push(Value::Object(obj.clone()));
                }
                obj.remove("interface");
                refs.push(Value::Object(obj));
            }
            metadata.insert("interface_refs".into(), Value::Array(refs));
            if !private.is_empty() {
                metadata.insert("private_interfaces".into(), Value::Array(private));
            }
        }
        push_words(&mut abi, &[strings.order.len() as u32]);
        encode_value(&mut abi, &Value::Object(metadata), &mut strings, None)?;
    }

    let strings_encoded = strings.encoded();
    let payloads: [&[u8]; 9] = [
        &strings_encoded,
        &modules,
        &exports,
        &bodies,
        &edges,
        &nodes_sec,
        &operands_sec,
        &contracts.data,
        &abi,
    ];
    let mut offset = FLAT_HEADER_SIZE as u32;
    let mut sections = Vec::with_capacity(72);
    for p in &payloads {
        push_words(&mut sections, &[offset, p.len() as u32]);
        offset += p.len() as u32;
    }
    let mut result = Vec::with_capacity(offset as usize);
    result.extend_from_slice(STRUCTURED_ABI_MAGIC);
    push_words(&mut result, &[offset, 1]);
    result.extend_from_slice(&sections);
    for p in &payloads {
        result.extend_from_slice(p);
    }
    Ok(result)
}

pub fn publish(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temp.write_all(data).map_err(|e| e.to_string())?;
    temp.flush().map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
