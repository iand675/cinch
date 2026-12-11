//! Binary interface packages borrowed from an immutable package artifact.

use crate::interface::{Iface, JsonValue, ParseError};
use crate::total::CheckedGraph;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

mod flat;
mod writer;
use flat::FlatBodies;
pub(crate) use flat::PackedClosure;
pub(crate) use writer::{encode_interfaces, publish, publish_interfaces};

const HEADER: usize = 88;
const MODULE_ROW: usize = 36;
const BODY_ROW: usize = 32;

type Decode<T> = Result<T, ParseError>;
pub(crate) type Identities = BTreeMap<String, (u32, String)>;

fn invalid(reason: &str) -> ParseError {
    ParseError::from(reason.to_owned())
}

fn words<const N: usize>(data: &[u8], at: usize) -> Decode<[u32; N]> {
    let end = at
        .checked_add(N * 4)
        .ok_or_else(|| invalid("word offset overflow"))?;
    let data = data
        .get(at..end)
        .ok_or_else(|| invalid("truncated package word"))?;
    let mut words = [0; N];
    for (word, window) in words.iter_mut().zip(data.chunks_exact(4)) {
        *word = u32::from_le_bytes(window.try_into().unwrap());
    }
    Ok(words)
}

#[crate::grows_stack]
fn span(area: &[u8], start: u32, length: u32) -> Decode<&[u8]> {
    let start = start as usize;
    let end = start
        .checked_add(length as usize)
        .ok_or_else(|| invalid("span overflow"))?;
    area.get(start..end)
        .ok_or_else(|| invalid("package span outside its section"))
}

#[crate::grows_stack]
fn text(area: &[u8], start: u32, length: u32) -> Decode<&str> {
    std::str::from_utf8(span(area, start, length)?)
        .map_err(|_| invalid("invalid UTF-8 in interface package"))
}

#[derive(Clone, Copy)]
struct Strings<'a> {
    data: &'a [u8],
    spans: &'a [u8],
}

impl<'a> Strings<'a> {
    fn open(section: &'a [u8]) -> Decode<Self> {
        let [count] = words(section, 0)?;
        let end = (count as usize)
            .checked_mul(8)
            .and_then(|n| n.checked_add(4))
            .ok_or_else(|| invalid("invalid package string table length"))?;
        let data = section
            .get(end..)
            .ok_or_else(|| invalid("truncated package string table"))?;
        Ok(Self {
            data,
            spans: &section[4..end],
        })
    }

    #[crate::grows_stack]
    fn get(self, id: u32) -> Decode<&'a str> {
        let row = (id as usize)
            .checked_mul(8)
            .ok_or_else(|| invalid("invalid package string index"))?;
        let [start, len] = words(self.spans, row)?;
        text(self.data, start, len)
    }

    fn prefix(self, count: u32) -> Decode<Self> {
        let bytes = (count as usize)
            .checked_mul(8)
            .and_then(|length| self.spans.get(..length))
            .ok_or_else(|| invalid("invalid structured ABI string boundary"))?;
        Ok(Self { spans: bytes, ..self })
    }
}

struct Package<'a> {
    contract_strings: Strings<'a>,
    all_strings: Strings<'a>,
    modules: &'a [u8],
    bodies: FlatBodies<'a>,
    documents: &'a [u8],
    abi: &'a [u8],
}

pub(crate) fn read_abi(path: &Path) -> Result<JsonValue, crate::Error> {
    read_package(path, |bytes| {
        let package = Package::open(bytes.bytes())?;
        let defs = package.bodies.check(Arc::clone(bytes))?;
        package.abi(Some(&defs))
    })
}

pub(crate) fn read_abi_and_identities(path: &Path) -> Result<(JsonValue, Identities), crate::Error> {
    read_package(path, |bytes| {
        let package = Package::open(bytes.bytes())?;
        let defs = package.bodies.check(Arc::clone(bytes))?;
        Ok((package.abi(Some(&defs))?, package.identities(bytes)?))
    })
}

/// The decoder projects the checked graph from this exact wire root.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[derive(crate::Snap)]
pub(crate) struct PackedBody {
    root: Box<str>,
    graph: CheckedGraph,
}

impl PackedBody {
    pub(crate) fn root(&self) -> &str {
        &self.root
    }

    pub(crate) fn graph(&self) -> &CheckedGraph {
        &self.graph
    }
}

impl<'a> Package<'a> {
    #[crate::grows_stack]
    fn open(file: &'a [u8]) -> Decode<Self> {
        let [length, format] = words(file, 8)?;
        if file.get(..8) != Some(b"CINCHPK1") || length as usize != file.len() || format != 1 {
            return Err(invalid("invalid interface package header"));
        }
        let mut sections = [&file[..0]; 9];
        let mut next = HEADER;
        for (i, section) in sections.iter_mut().enumerate() {
            let [start, length] = words(file, 16 + 8 * i)?;
            if start as usize != next {
                return Err(invalid("invalid interface package section directory"));
            }
            *section = span(file, start, length)?;
            next += section.len();
        }
        let [strings, modules, values, bodies, edges, nodes, operands, documents, abi] = sections;
        if next != file.len()
            || modules.len() % MODULE_ROW != 0
            || values.len() % 32 != 0
            || bodies.len() % BODY_ROW != 0
            || edges.len() % 4 != 0
        {
            return Err(invalid("mis-sized interface package section"));
        }
        let all_strings = Strings::open(strings)?;
        let contract_strings = if !abi.is_empty() {
            let [contract_count] = words(abi, 0)?;
            all_strings.prefix(contract_count)?
        } else {
            all_strings
        };
        Ok(Self {
            contract_strings,
            all_strings,
            modules,
            bodies: FlatBodies::open(contract_strings, bodies, edges, nodes, operands)?,
            documents,
            abi,
        })
    }

    fn abi(&self, definitions: Option<&Arc<flat::CheckedTable>>) -> Decode<JsonValue> {
        let value = self.abi.get(4..).ok_or_else(|| invalid("missing structured package ABI"))?;
        Document::decode(self.all_strings, value, definitions)
    }

    fn identities(&self, bytes: &Arc<PackageBytes>) -> Decode<Identities> {
        let mut interfaces = BTreeMap::new();
        let _ = self.visit_contracts(bytes, |hash, iface| {
            if interfaces.insert(iface.module, (iface.runtime_abi, hash)).is_some() {
                return Err(invalid("duplicate package module"));
            }
            Ok(())
        })?;
        Ok(interfaces)
    }

    fn visit_contracts(
        &self,
        bytes: &Arc<PackageBytes>,
        mut visit: impl FnMut(String, Iface) -> Decode<()>,
    ) -> Decode<Arc<flat::CheckedTable>> {
        let definitions = self.bodies.check(Arc::clone(bytes))?;
        let count = self.modules.len() / MODULE_ROW;
        let mut seen = vec![false; count];
        for rank in self.modules.chunks_exact(MODULE_ROW) {
            let [id] = words(rank, 32)?;
            let Some(slot) = seen.get_mut(id as usize) else {
                return Err(invalid("invalid package manifest index"));
            };
            if std::mem::replace(slot, true) {
                return Err(invalid("duplicate package manifest index"));
            }
            let row = id as usize * MODULE_ROW;
            let [name_at, name_len, hash_at, hash_len, _, _, doc_at, doc_len, _] =
                words(self.modules, row)?;
            let name = text(self.contract_strings.data, name_at, name_len)?;
            let hash = text(self.contract_strings.data, hash_at, hash_len)?;
            let input = span(self.documents, doc_at, doc_len)?;
            let value = Document::decode(self.contract_strings, input, Some(&definitions))?;
            let iface = Iface::from_document(&value)?;
            if iface.module != name || iface.iface_hash() != hash {
                return Err(invalid("package interface identity mismatch"));
            }
            visit(hash.into(), iface)?;
        }
        Ok(definitions)
    }
}

struct Document<'a> {
    strings: Strings<'a>,
    source: &'a [u8],
    definitions: Option<&'a Arc<flat::CheckedTable>>,
    at: usize,
}

impl<'a> Document<'a> {
    fn decode(
        strings: Strings<'a>,
        source: &'a [u8],
        definitions: Option<&'a Arc<flat::CheckedTable>>,
    ) -> Decode<JsonValue> {
        let mut state = Document {
            strings,
            source,
            definitions,
            at: 0,
        };
        let value = state.value()?;
        if state.at != source.len() {
            return Err(invalid("trailing bytes in structured contract"));
        }
        Ok(value)
    }

    fn take<const N: usize>(&mut self) -> Decode<[u32; N]> {
        let values = words(self.source, self.at)?;
        self.at += N * 4;
        Ok(values)
    }

    fn count(&mut self, minimum_bytes: usize) -> Decode<usize> {
        let [count] = self.take()?;
        let count = count as usize;
        if count > (self.source.len() - self.at) / minimum_bytes {
            return Err(invalid("truncated structured contract entries"));
        }
        Ok(count)
    }

    fn string(&mut self) -> Decode<&'a str> {
        let [id] = self.take()?;
        self.strings.get(id)
    }

    #[crate::grows_stack]
    fn value(&mut self) -> Decode<JsonValue> {
        let [tag] = self.take()?;
        Ok(match tag {
            0 => JsonValue::Null,
            1 => JsonValue::Bool(false),
            2 => JsonValue::Bool(true),
            3 => {
                let [lo, hi] = self.take()?;
                JsonValue::Num(u64::from(lo) | u64::from(hi) << 32)
            }
            4 => JsonValue::Str(self.string()?.into()),
            5 => {
                let count = self.count(4)?;
                JsonValue::Arr(
                    (0..count)
                        .map(|_| self.value())
                        .collect::<Decode<_>>()?,
                )
            }
            6 => {
                let count = self.count(8)?;
                let mut fields = BTreeMap::new();
                let mut previous = None;
                for _ in 0..count {
                    let name = self.string()?;
                    if previous.is_some_and(|earlier| earlier >= name) {
                        return Err(invalid("unordered or duplicate structured contract field"));
                    }
                    previous = Some(name);
                    fields.insert(name.to_owned(), self.value()?);
                }
                JsonValue::Obj(fields)
            }
            9 => {
                let Some(table) = self.definitions else {
                    return Err(invalid("unexpected packed body root"));
                };
                let [root_id] = self.take()?;
                let root = table.definition_name(root_id)?;
                let graph = CheckedGraph::from_packed(table.closure_by_id(root_id)?);
                JsonValue::PackedBody(PackedBody { root: root.into(), graph })
            }
            _ => return Err(invalid("unknown or unsupported structured contract tag")),
        })
    }

}

#[cfg(unix)]
mod mapping {
    use std::os::fd::AsRawFd;
    use std::ptr::NonNull;

    pub(super) struct Mapping {
        address: NonNull<u8>,
        len: usize,
    }

    /// A mapped package is this process's view of a file. Checker state
    /// that holds one is not carried by a base snapshot: the writer is
    /// refused and the cache keeps checking the base from source.
    impl crate::snap::Snap for Mapping {
        fn put(&self, w: &mut crate::snap::Writer) {
            w.refuse("the checker holds a mapped interface package");
        }
        fn get(_: &mut crate::snap::Reader<'_>) -> crate::snap::SnapResult<Self> {
            Err(crate::snap::SnapError("a mapped interface package is never encoded".into()))
        }
    }

    // The mapping is read only and its owner keeps the inode immutable.
    // Shared references can read its bytes, and only drop unmaps it.
    unsafe impl Send for Mapping {}
    unsafe impl Sync for Mapping {}

    impl Mapping {
        /// The package publisher writes a fresh inode and replaces by rename.
        /// A caller must keep the mapped inode immutable until drop.
        pub(super) unsafe fn open(file: &std::fs::File) -> std::io::Result<Self> {
            let meta = file.metadata()?;
            if !meta.is_file() || meta.len() == 0 || meta.len() > u32::MAX as u64 {
                return Err(std::io::Error::other(
                    "invalid interface package length or file kind",
                ));
            }
            let len = meta.len() as usize;
            let raw = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    len,
                    libc::PROT_READ,
                    libc::MAP_PRIVATE,
                    file.as_raw_fd(),
                    0,
                )
            };
            if raw == libc::MAP_FAILED {
                return Err(std::io::Error::last_os_error());
            }
            let address = NonNull::new(raw.cast()).ok_or_else(|| {
                unsafe { libc::munmap(raw, len) };
                std::io::Error::other("could not map interface package at a non-null address")
            })?;
            Ok(Self { address, len })
        }

        pub(super) fn bytes(&self) -> &[u8] {
            unsafe { std::slice::from_raw_parts(self.address.as_ptr(), self.len) }
        }
    }

    impl Drop for Mapping {
        fn drop(&mut self) {
            unsafe { libc::munmap(self.address.as_ptr().cast(), self.len) };
        }
    }
}

#[cfg(unix)]
use mapping::Mapping as PackageBytes;

#[cfg(not(unix))]
#[derive(crate::Snap)]
struct PackageBytes(Vec<u8>);

#[cfg(not(unix))]
impl PackageBytes {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// Read every verified interface. Checked body views share this file's backing.
/// The caller verifies the same name and digest against the object manifest.
#[cfg(test)]
pub(crate) fn read_verified_identities(path: &Path) -> Result<Identities, crate::Error> {
    read_package(path, |bytes| Package::open(bytes.bytes())?.identities(bytes))
}

pub(crate) fn read_interfaces(path: &Path) -> crate::Result<Vec<(Iface, String)>> {
    read_contract_package(path, false, None).map(|(rows, _)| rows)
}

pub(crate) fn read_interfaces_with_abi(path: &Path) -> crate::Result<(Vec<(Iface, String)>, Option<JsonValue>)> {
    read_contract_package(path, true, None)
}

pub(crate) fn read_meta_units(path: &Path) -> crate::Result<Option<JsonValue>> {
    let (_, abi) = read_interfaces_with_abi(path)?;
    Ok(abi.and_then(|v| match v {
        JsonValue::Obj(mut map) => map.remove("meta_units"),
        _ => None,
    }))
}

pub(crate) fn read_cached_interfaces(path: &Path, digest: &str) -> crate::Result<Vec<(Iface, String)>> {
    read_contract_package(path, false, Some(digest)).map(|(rows, _)| rows)
}

pub(crate) fn wire_digest(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

fn read_contract_package(
    path: &Path,
    include_abi: bool,
    expected_digest: Option<&str>,
) -> crate::Result<(Vec<(Iface, String)>, Option<JsonValue>)> {
    read_package(path, |bytes| {
        if expected_digest.is_some_and(|digest| wire_digest(bytes.bytes()) != digest) {
            return Err(invalid("interface package digest mismatch"));
        }
        let package = Package::open(bytes.bytes())?;
        let mut contracts = Vec::with_capacity(package.modules.len() / MODULE_ROW);
        let definitions = package.visit_contracts(bytes, |hash, iface| {
            contracts.push((iface, hash));
            Ok(())
        })?;
        let names: std::collections::BTreeSet<_> = contracts.iter().map(|(iface, _)| &iface.module).collect();
        if names.len() != contracts.len() {
            return Err(invalid("duplicate package module"));
        }
        let abi = (include_abi && !package.abi.is_empty())
            .then(|| package.abi(Some(&definitions)))
            .transpose()?;
        Ok((contracts, abi))
    })
}

#[cfg(test)]
pub(crate) fn read_verified_contracts(path: &Path) -> crate::Result<(Vec<(Iface, String)>, JsonValue)> {
    read_package(path, |bytes| {
        let package = Package::open(bytes.bytes())?;
        let mut contracts = Vec::new();
        let definitions = package.visit_contracts(bytes, |hash, iface| {
            contracts.push((iface, hash));
            Ok(())
        })?;
        Ok((contracts, package.abi(Some(&definitions))?))
    })
}

#[cfg(test)]
pub(crate) fn rewrite_abi(path: &Path, edit: impl FnOnce(&mut JsonValue)) -> crate::Result<()> {
    let (contracts, mut abi) = read_verified_contracts(path)?;
    edit(&mut abi);
    let rows: Vec<_> = contracts.iter().map(|(iface, hash)| (iface, hash.as_str())).collect();
    publish(path, &rows, &abi)
}

fn read_package<T>(path: &Path, decode: impl FnOnce(&Arc<PackageBytes>) -> Decode<T>) -> Result<T, crate::Error> {
    let error =
        |error: &dyn std::fmt::Display| crate::Error::plain(format!("{}: {error}", path.display()));
    let file = std::fs::File::open(path).map_err(|e| error(&e))?;
    #[cfg(unix)]
    let bytes = Arc::new(unsafe { PackageBytes::open(&file) }.map_err(|e| error(&e))?);
    #[cfg(not(unix))]
    let bytes = {
        let mut owned = Vec::new();
        std::io::Read::read_to_end(&mut &file, &mut owned).map_err(|e| error(&e))?;
        Arc::new(PackageBytes(owned))
    };
    decode(&bytes).map_err(|e| error(&e))
}

#[cfg(test)]
mod m1_3b_tests {
    use super::*;
    use crate::interface::{
        CallSummaryExport, FlowEdgeExport, Iface, IfaceRef, MetaFactExport, MetaRuleExport,
        MetaSchemaExport, OpenVariantExport, QuantifierExport, ResolvedScheme, ValueExport,
        SCHEMA_VERSION,
    };

    #[test]
    fn cinchpk1_v11_binary_roundtrip_quantifiers_meta_units_and_scc() {
        assert_eq!(SCHEMA_VERSION, 11);
        let dir = tempfile::tempdir().unwrap();
        let cpk_path = dir.path().join("test_v11.cpk");

        let mut iface_a = Iface::new("A", "src_a");
        iface_a.schema = SCHEMA_VERSION;
        iface_a.scc_hash = Some("scc_ab_digest".to_string());
        iface_a.imports.push(IfaceRef {
            module: "B".to_string(),
            in_scc: true,
            iface_hash: "hash_b".to_string(),
        });
        iface_a.exports.values.push(ValueExport {
            name: "poly-fn".to_string(),
            total_body: None,
            keyed_ordering: None,
            kernel: None,
            scheme: "forall {a} b. a -> b".to_string(),
            resolved: Some(ResolvedScheme {
                measures: vec![],
                scheme: "forall {a} b. a -> b".to_string(),
                nominals: vec![],
                quantifiers: vec![
                    QuantifierExport {
                        name: "a".to_string(),
                        slot_kind: "Type".to_string(),
                        slot_index: 0,
                        specific: false,
                    },
                    QuantifierExport {
                        name: "b".to_string(),
                        slot_kind: "Type".to_string(),
                        slot_index: 1,
                        specific: true,
                    },
                ],
            }),
            symbol: "A.poly-fn".to_string(),
            arity: 1,
        });
        iface_a.meta_schemas.push(MetaSchemaExport {
            name: "user/A/Tag".to_string(),
            kind: "SetTable".to_string(),
            scope: "Package".to_string(),
            primary_key: vec!["sym".to_string()],
            columns: vec![
                ("sym".to_string(), "Symbol".to_string()),
                ("score".to_string(), "Nat".to_string()),
            ],
            lattice_kind: None,
            widen_after: None,
            is_private: false,
        });
        iface_a.meta_facts.push(MetaFactExport::from_serde(
            "user/A/Tag",
            vec![serde_json::json!(["A.poly-fn", 7])],
            false,
        ));
        iface_a.meta_rules.push(MetaRuleExport::from_serde(
            "A",
            "world-rule",
            false,
            "Step4World",
            false,
            &serde_json::json!({"op": "Scan", "table": "world/meta/modules"}),
            vec!["world/meta/modules".to_string()],
            vec!["compiler/Diagnostic".to_string()],
        ));
        iface_a.open_variants.push(OpenVariantExport {
            type_identity: "A.Ext".to_string(),
            ctor_name: "MkExt".to_string(),
            ctor_symbol: "A.MkExt".to_string(),
            tag_hint: 42,
            fields: vec!["Int".to_string()],
            resolved: None,
        });
        iface_a.call_summary = CallSummaryExport {
            calls: vec![("A.poly-fn".to_string(), "B.helper".to_string(), true)],
            method_calls: vec![],
            effect_ops: vec![],
            handler_bindings: vec![],
            param_calls: vec![("A.poly-fn".to_string(), 0, false)],
            arg_fns: vec![],
            fn_allocs: vec![("A.poly-fn".to_string(), false)],
            flow_summary: vec![(
                "A.poly-fn".to_string(),
                vec![FlowEdgeExport {
                    param_index: 0,
                    param_path: vec!["x".to_string()],
                    ret_path: vec![],
                    kind: "Direct".to_string(),
                }],
            )],
            summary_digest: String::new(),
        };
        iface_a.call_summary.canonicalize_and_digest();

        let h_a = iface_a.iface_hash();
        let meta_def = crate::total::Definition {
            identity: "A.meta_helper".to_string(),
            parameters: vec![crate::total::Sort::Nat],
            result: crate::total::Sort::Nat,
            body: crate::total::Expr::Local(0),
        };
        let meta_graph = crate::total::CheckedGraph::check(vec![meta_def])
            .expect("valid checked graph")
            .closure(["A.meta_helper"])
            .expect("closure");
        let abi = JsonValue::Obj(
            [
                ("schema".to_string(), JsonValue::Num(11)),
                (
                    "meta_units".to_string(),
                    JsonValue::Arr(vec![JsonValue::Obj(
                        [
                            ("unit".to_string(), JsonValue::Str("A.meta_helper".to_string())),
                            ("symbol".to_string(), JsonValue::Str("A.meta_helper".to_string())),
                            ("total_body".to_string(), JsonValue::PackedGraph(meta_graph)),
                        ]
                        .into_iter()
                        .collect(),
                    )]),
                ),
            ]
            .into_iter()
            .collect(),
        );
        publish(&cpk_path, &[(&iface_a, h_a.as_str())], &abi).expect("publish CINCHPK1 v11");

        let bytes = std::fs::read(&cpk_path).expect("read cpk");
        assert!(bytes.starts_with(b"CINCHPK1"), "magic must be CINCHPK1");
        assert!(!bytes.windows(8).any(|w| w == b"CINCHPK4"));

        let (ifaces, abi_back) = read_interfaces_with_abi(&cpk_path).expect("read_interfaces_with_abi");
        assert_eq!(ifaces.len(), 1);
        let (back, hash_back) = &ifaces[0];
        assert_eq!(hash_back, &h_a);
        assert_eq!(back.schema, 11);
        assert_eq!(back.scc_hash.as_deref(), Some("scc_ab_digest"));
        assert_eq!(back.imports.len(), 1);
        assert!(back.imports[0].in_scc);
        assert_eq!(back.meta_schemas.len(), 1);
        assert_eq!(back.meta_facts.len(), 1);
        assert_eq!(back.meta_rules.len(), 1);
        assert_eq!(back.open_variants.len(), 1);
        assert_eq!(back.call_summary.flow_summary.len(), 1);
        assert_eq!(
            back.call_summary.summary_digest,
            iface_a.call_summary.summary_digest
        );
        let q_back = &back.exports.values[0]
            .resolved
            .as_ref()
            .expect("resolved scheme")
            .quantifiers;
        assert_eq!(q_back.len(), 2);
        assert!(!q_back[0].specific);
        assert!(q_back[1].specific);
        let meta_units = read_meta_units(&cpk_path)
            .expect("read_meta_units")
            .expect("meta_units present");
        let JsonValue::Arr(units_arr) = meta_units else {
            panic!("expected meta_units array");
        };
        assert_eq!(units_arr.len(), 1);
        let JsonValue::Obj(ref unit_map) = units_arr[0] else {
            panic!("expected meta_units entry object");
        };
        match unit_map.get("total_body") {
            Some(JsonValue::PackedBody(pb)) => {
                assert_eq!(pb.root(), "A.meta_helper");
            }
            other => panic!("expected native PackedBody in meta_units, got: {other:?}"),
        }
        assert!(abi_back.is_some());
    }
}
