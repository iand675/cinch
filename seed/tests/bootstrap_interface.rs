//! Rung: reading a compiled module interface (`Cinch.Interface`).
//!
//! A self-hosted compiler consumes its dependencies' compiled artifacts
//! instead of re-parsing their sources, so this test proves the rung reads a
//! real one, with nothing taken on trust:
//!
//!   1. a small project (`Dep`, `Lib`, `Main`) is compiled by the driver,
//!      which packs the `Lib` contract into `build/Main.cpk`;
//!   2. the artifact's bytes, the module's own source bytes, and the expected
//!      answers are handed to `compiler/programs/Run.Interface.cinch` as files
//!      and fixed expectations;
//!   3. the program, compiled once through the real driver, exits 0 only
//!      when every answer holds, and its report on standard output carries the
//!      contract text the interface identity was recomputed over;
//!   4. one byte of the artifact (or of the source, or of a second read of the
//!      artifact) is altered per negative case, and the exit code names which
//!      answer failed.
//!
//! The identity expectation is computed here, not read from the compiler:
//! `schema12_contract` applies the seed's schema 12 projection to a parsed
//! `serde_json::Value` and `canonical_json` reprints it, and `fnv1a64` hashes
//! the result. That independent rule must equal `Iface::iface_hash` before it
//! is used as the program's expectation, so a change to the compiler's
//! projection that this file did not also make fails loudly. `SHA-256` is
//! implemented here too, so answer 11 is not the runtime confirming itself.
//!
//! Answer numbers the exit code can be, in the order the program evaluates
//! them: 1 the artifact does not parse, 2 module name, 3 schema version,
//! 4 source hash, 5 value names, 6 scheme non-empty, 7 scheme stability,
//! 8 imported module names, 9 fixity rows, 12 a field the identity rule needs,
//! 10 the recomputed interface identity, 11 the source's SHA-256.

mod common;

use std::path::Path;
use std::process::Command;

const INTERFACE_SRC: &str = include_str!("../../compiler/cinch/interface.cinch");
const RUN_SRC: &str = include_str!("../../compiler/programs/Run.Interface.cinch");

/// The module whose interface is read: a data type, an operator with a fixity
/// declaration, a value used through an operator, and an import, so the
/// artifact has an import list, a value list and a fixity row to read. Raw
/// literals on purpose: the bytes written into the project and the bytes
/// handed to the program as "the module's own source" must be identical, and
/// `\`-continuations would strip the indentation the language's layout needs.
fn lib_src_src() -> &'static str {
    common::cinch_corpus::source("bootstrap_interface", "lib_src")
}

fn dep_src_src() -> &'static str {
    common::cinch_corpus::source("bootstrap_interface", "dep_src")
}

fn main_src_src() -> &'static str {
    common::cinch_corpus::source("bootstrap_interface", "main_src")
}

// ---------------------------------------------------------------- hashing

/// FNV-1a 64, the hash the interface records: `interface::content_hash` for
/// the source hash, and the rule `Iface::iface_hash` applies to the contract.
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// SHA-256 (FIPS 180-4), lowercase hex: an implementation independent of the
/// runtime's `cinch.runtime.textSha256`, pinned to the standard vector in
/// `sha256_is_sha256` below. It is what the program's answer 11 is checked
/// against, so the check is not the runtime confirming itself.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
        0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
        0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d) = (h[0], h[1], h[2], h[3]);
        let (mut e, mut f, mut g, mut hh) = (h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    let mut out = String::new();
    for v in h {
        out.push_str(&format!("{v:08x}"));
    }
    out
}

#[test]
fn sha256_is_sha256() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        "the test's own SHA-256 must be SHA-256"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

// ------------------------------------------------------------ the program

/// A Cinch string literal for these bytes. They must be UTF-8 (a Cinch
/// string is UTF-8 text); every byte outside printable ASCII is escaped, so
/// the literal is one line and the parser's escape set is respected.
fn cinch_lit(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' '..='~' => out.push(c),
            other => out.push_str(&format!("\\u{{{:X}}}", other as u32)),
        }
    }
    out.push('"');
    out
}

/// A `List String` literal in artifact order.
fn cinch_list(xs: &[String]) -> String {
    let mut out = String::from("Nil");
    for x in xs.iter().rev() {
        out = format!("Cons {} ({})", cinch_lit(x), out);
    }
    out
}

/// Everything the program is handed: the artifact's bytes, a second read of
/// them, the module's source bytes, and the SHA-256 the harness computed.
#[derive(Clone)]
struct Inputs {
    artifact: Vec<u8>,
    copy: Vec<u8>,
    source: String,
    sha256: String,
}

/// The reader program with the fixed expected answers substituted.
/// Each placeholder must occur exactly once, so a rename in the program
/// cannot silently skip a substitution.
fn program_of(exp: &Expect) -> String {
    let subs: [(&str, String); 6] = [
        ("expected-module = \"\"", format!("expected-module = {}", cinch_lit(&exp.module))),
        (
            "expected-source-hash = \"\"",
            format!("expected-source-hash = {}", cinch_lit(&exp.source_hash)),
        ),
        (
            "expected-iface-hash = \"\"",
            format!("expected-iface-hash = {}", cinch_lit(&exp.iface_hash)),
        ),
        ("expected-imports = Nil", format!("expected-imports = {}", cinch_list(&exp.imports))),
        (
            "expected-value-names = Nil",
            format!("expected-value-names = {}", cinch_list(&exp.values)),
        ),
        (
            "expected-fixity-rows = Nil",
            format!("expected-fixity-rows = {}", cinch_list(&exp.fixities)),
        ),
    ];
    let mut src = RUN_SRC.to_string();
    for (placeholder, replacement) in subs {
        assert_eq!(
            src.matches(placeholder).count(),
            1,
            "the program must carry `{placeholder}` exactly once"
        );
        src = src.replace(placeholder, &replacement);
    }
    src
}

fn write_inputs(dir: &Path, inputs: &Inputs) {
    for (name, bytes) in [
        ("artifact.json", inputs.artifact.as_slice()),
        ("artifact-copy.json", inputs.copy.as_slice()),
        ("source.txt", inputs.source.as_bytes()),
        ("source.sha256", inputs.sha256.as_bytes()),
    ] {
        std::fs::write(dir.join(name), bytes).expect("write reader input");
    }
}

// --------------------------------------------------------------- the run

/// Capture the reader's report and require a normal exit even for a case
/// expecting code 1: a signal must never count as the JSON refusal.
fn run_reader(dir: &Path, exe: &Path) -> (i32, String) {
    let out = Command::new(exe)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("run {}: {e}", exe.display()));
    (
        out.status.code().unwrap_or_else(|| panic!("reader terminated by signal: {}\n{}", out.status, String::from_utf8_lossy(&out.stderr))),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

// ------------------------------------------- the independent contract rule

/// JSON canonical bytes, the form every interface artifact is written in and
/// the form the identity hash is taken over: object keys in byte order, no
/// insignificant whitespace, integers in plain decimal, and the standard
/// escapes for the quote, the backslash, `\b`/`\f`/`\n`/`\r`/`\t` and the
/// remaining controls below U+0020.
///
/// This is deliberately a separate implementation from the compiler's
/// `JsonValue::write_canonical`, so the identity expectation below is not the
/// compiler confirming itself. It sorts keys and prints, nothing more.
fn canonical_json(value: &serde_json::Value) -> String {
    let mut out = String::new();
    write_canonical_json(value, &mut out);
    out
}

fn write_canonical_json(value: &serde_json::Value, out: &mut String) {
    match value {
        serde_json::Value::Null => out.push_str("null"),
        serde_json::Value::Bool(true) => out.push_str("true"),
        serde_json::Value::Bool(false) => out.push_str("false"),
        serde_json::Value::Number(n) => out.push_str(&n.to_string()),
        serde_json::Value::String(s) => write_canonical_str(s, out),
        serde_json::Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                write_canonical_json(item, out);
            }
            out.push(']');
        }
        serde_json::Value::Object(map) => {
            // `serde_json::Map` is a `BTreeMap` unless the `preserve_order`
            // feature is on (it is not: `seed/Cargo.toml` takes only
            // `arbitrary_precision`), so iteration is already byte order.
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                write_canonical_str(key, out);
                out.push(':');
                write_canonical_json(item, out);
            }
            out.push('}');
        }
    }
}

fn write_canonical_str(value: &str, out: &mut String) {
    out.push('"');
    // Every byte that needs an escape is ASCII, so only ASCII bytes are
    // rewritten; a multi-byte UTF-8 scalar is copied through whole.
    let mut start = 0;
    for (index, byte) in value.bytes().enumerate() {
        let escape = match byte {
            b'"' => Some("\\\""),
            b'\\' => Some("\\\\"),
            0x08 => Some("\\b"),
            0x0c => Some("\\f"),
            b'\n' => Some("\\n"),
            b'\r' => Some("\\r"),
            b'\t' => Some("\\t"),
            0..=0x1f => None,
            _ => continue,
        };
        out.push_str(&value[start..index]);
        match escape {
            Some(text) => out.push_str(text),
            None => out.push_str(&format!("\\u00{byte:02x}")),
        }
        start = index + 1;
    }
    out.push_str(&value[start..]);
    out.push('"');
}

/// The schema 12 contract projection, applied to a parsed artifact
/// (design/interface-checking.md section 3.3, decision 3): drop the root
/// `provenance`, blank `source_hash` and `compiler`, clear `units`, drop
/// `exports.typed_templates`, `exports.prim_evidence` and
/// `exports.family_layout.units`, reduce `exports.native_module` to its header
/// half, and reduce `call_summary` to its digest.
fn schema12_contract(value: &serde_json::Value) -> serde_json::Value {
    let mut doc = value.clone();
    let object = doc.as_object_mut().expect("the artifact is an object");
    object.remove("provenance");
    object.insert("source_hash".into(), "".into());
    object.insert("compiler".into(), "".into());
    object.insert("units".into(), serde_json::json!([]));
    if let Some(summary) = object.get_mut("call_summary") {
        let digest = summary
            .get("summary_digest")
            .cloned()
            .unwrap_or_else(|| "".into());
        *summary = serde_json::json!({ "summary_digest": digest });
    }
    if let Some(exports) = object.get_mut("exports").and_then(|e| e.as_object_mut()) {
        exports.remove("typed_templates");
        exports.remove("prim_evidence");
        if let Some(layout) = exports.get_mut("family_layout").and_then(|l| l.as_object_mut()) {
            layout.remove("units");
        }
        if let Some(table) = exports.get_mut("native_module").and_then(|t| t.as_object_mut()) {
            table.remove("source_hash");
            table.remove("bindings");
            table.remove("unsupported");
            if let Some(rows) = table.get_mut("declarations").and_then(|r| r.as_array_mut()) {
                // `native_wire::split_implementation`: a `DFun` or `DWorld`
                // row is implementation only; a `DPrim` whose every
                // `PrimBody` is verified and justified keeps a header with
                // each fragment nulled; every other row is header only.
                for row in rows.iter_mut() {
                    project_primitive(row);
                }
                rows.retain(|row| row_tag(row) != Some("DFun") && row_tag(row) != Some("DWorld"));
            }
        }
    }
    doc
}

/// The tag of a tagged declaration row (`["DSig", ...]`), or `None` when the
/// row is not a tagged array.
fn row_tag(row: &serde_json::Value) -> Option<&str> {
    row.as_array()
        .and_then(|items| items.first())
        .and_then(|tag| tag.as_str())
}

/// `native_wire::project_primitive`, over a mutable row: for a `DPrim` whose
/// every `PrimBody` is verified (its third field is `false`) and justified
/// (its fifth field is not null), null each body's target fragment (its third
/// element) in place. A `DAttributed` wrapper projects its inner row. Returns
/// whether the row projects; a row that does not is left untouched.
fn project_primitive(row: &mut serde_json::Value) -> bool {
    let Some(items) = row.as_array_mut() else { return false };
    if items.first().and_then(|tag| tag.as_str()) == Some("DAttributed") {
        // `["DAttributed", attributes, inner]`: recurse on the inner row.
        return match items.get_mut(2) {
            Some(inner) => project_primitive(inner),
            None => false,
        };
    }
    let is_prim = items.first().and_then(|tag| tag.as_str()) == Some("DPrim") && items.len() == 5;
    if !is_prim {
        return false;
    }
    let Some(bodies) = items.get_mut(4).and_then(|b| b.as_array_mut()) else {
        return false;
    };
    let justified = |body: &serde_json::Value| -> bool {
        let Some(fields) = body.as_array() else { return false };
        fields.first().and_then(|tag| tag.as_str()) == Some("PrimBody")
            && fields.len() == 8
            && fields[3] == serde_json::json!(false)
            && !fields[5].is_null()
    };
    if !bodies.iter().all(justified) {
        return false;
    }
    for body in bodies.iter_mut() {
        if let Some(fields) = body.as_array_mut() {
            fields[2] = serde_json::Value::Null;
        }
    }
    true
}

/// Every declaration row's tag in a `native_module` table, for the header/body
/// assertions.
fn row_tags(table: &serde_json::Value) -> Vec<&str> {
    table["declarations"]
        .as_array()
        .map(|rows| rows.iter().filter_map(row_tag).collect())
        .unwrap_or_default()
}

/// The body rows the seed would record for a table: `DFun`, `DWorld`, and the
/// whole original row for a `DPrim` whose every body is verified and
/// justified (`native_wire::split_implementation`).
fn body_rows(table: &serde_json::Value) -> Vec<serde_json::Value> {
    table["exports"]["native_module"]["declarations"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter(|row| {
                    let tag = row_tag(row);
                    if tag == Some("DFun") || tag == Some("DWorld") {
                        return true;
                    }
                    let mut copy = (*row).clone();
                    project_primitive(&mut copy)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The tags of [`body_rows`], in order.
fn body_tags(table: &serde_json::Value) -> Vec<String> {
    body_rows(table)
        .iter()
        .map(|row| row_tag(row).unwrap_or("").to_string())
        .collect()
}

// ---------------------------------------------------------- expectations

/// The answers read from the compiler's own model of the artifact.
struct Expect {
    module: String,
    source_hash: String,
    iface_hash: String,
    imports: Vec<String>,
    values: Vec<String>,
    fixities: Vec<String>,
    contract: String,
}

/// The artifact for `Lib` from a freshly compiled project, and the answers
/// read from it by `cinch::interface`.
///
/// The driver no longer writes loose `<Module>.cinchif` files (that writer
/// was removed when build contracts moved into packed `CINCHPK1` packages), so
/// the artifact this test reads is the `Lib` document inside `build/Main.cpk`,
/// read back through the same public `Iface` API the compiler uses. The bytes
/// the reader is handed are the document's canonical serialization, which is
/// exactly what a loose artifact would have contained.
fn compiled_artifact() -> (Vec<u8>, Expect) {
    let dir = common::project(
        "iface-src",
        &[
            ("Dep.cinch", dep_src_src()),
            ("Lib.cinch", lib_src_src()),
            ("Main.cinch", main_src_src()),
        ],
    );
    common::check_library_fixture_native(&dir, "Main.cinch").expect("the sample project must check");
    let iface = cinch::interface::read_package(&dir.join("build/Main.cpk"))
        .expect("the driver wrote the checked package")
        .into_iter()
        .map(|(iface, _)| iface)
        .find(|iface| iface.module == "Lib")
        .expect("the package holds the Lib contract");
    let artifact = iface.to_json().into_bytes();
    common::cleanup(&dir);

    let text = String::from_utf8(artifact.clone()).expect("the artifact is UTF-8 JSON");
    // The driver writes the artifact in Text.Json's canonical form: keys in
    // byte order, no insignificant whitespace, no trailing newline. The file
    // is a fixed point of parse-then-canonical-print; pinning that here means
    // a regression to a pretty writer fails loudly rather than silently
    // changing every layout-dependent expectation.
    let iface = cinch::interface::Iface::from_json(&text).expect("the artifact parses as an interface");
    assert_eq!(
        text,
        iface.to_json(),
        "the artifact on disk is the canonical serialization of the interface"
    );
    assert!(
        !text.contains('\n') && !text.contains('\t'),
        "the canonical form has no insignificant whitespace"
    );

    // The artifact records the FNV-1a 64 of its own source text.
    let source_hash = cinch::interface::content_hash(lib_src_src());
    assert_eq!(
        iface.source_hash, source_hash,
        "the artifact records the FNV of the source it was compiled from"
    );
    assert_eq!(iface.module, "Lib");

    // The identity rule, computed independently of the compiler's own
    // implementation. The seed writes schema 12, whose contract projection
    // drops more than the three root fields schema 10 blanked
    // (design/interface-checking.md section 3.3, decision 3):
    //
    //   * root `provenance` (source positions are representation);
    //   * `exports.typed_templates` and `exports.prim_evidence` (checked
    //     instantiation bodies are implementation, covered by the body hash);
    //   * `exports.family_layout.units` (the closed-type copy list is
    //     implementation);
    //   * the declaration table's body half: the `DFun` rows, plus its
    //     `source_hash`, `bindings` and `unsupported` keys;
    //   * every `call_summary` field except `summary_digest`.
    //
    // This test does not call `Iface::iface_hash` to build the expectation: it
    // applies those rules to a parsed `serde_json::Value` and canonicalizes
    // the result here, so a change to the compiler's projection that this file
    // did not also make fails the equality below rather than silently moving
    // both sides together.
    assert_eq!(
        iface.schema,
        cinch::interface::SCHEMA_VERSION,
        "the seed writes the schema this rule is stated for"
    );
    let parsed: serde_json::Value =
        serde_json::from_str(&text).expect("the artifact is JSON for the independent projection");
    let contract = canonical_json(&schema12_contract(&parsed));
    let rule = fnv1a64(contract.as_bytes()).to_string();
    assert_eq!(
        rule,
        iface.iface_hash(),
        "the identity rule is the FNV of the independently projected contract"
    );
    assert!(
        !contract.contains("\"provenance\""),
        "the contract drops provenance"
    );
    assert!(
        !contract.contains("\"typed_templates\"") && !contract.contains("\"prim_evidence\""),
        "the contract drops the checked instantiation bodies"
    );
    assert!(
        contract.contains("\"source_hash\":\"\"") && contract.contains("\"compiler\":\"\""),
        "the contract blanks the input identity and the producer"
    );
    assert!(contract.contains("\"units\":[]"), "units cleared");
    // The declaration table loses its bodies and keeps its headers. The seed
    // emits a `DFun` row per top-level equation (the bodies compile-time
    // evaluation reads) and no row for a top-level `ValueSig`, `Data` or
    // `Prim` (`native_wire`'s declaration walk), so this fixture's table is a
    // run of `DFun` rows and the projection empties it. A header row, if the
    // table had one, would stay; the projection drops by tag, not by position,
    // which the `DSig`-bearing synthetic table below checks.
    let headers = &parsed["exports"]["native_module"];
    assert!(
        headers.is_object(),
        "Lib publishes a declaration table to project"
    );
    assert!(
        row_tags(headers).contains(&"DFun"),
        "the table carries at least one body row to drop"
    );
    let projected = &schema12_contract(&parsed)["exports"]["native_module"];
    assert!(
        !row_tags(projected).contains(&"DFun"),
        "the contract drops every DFun body row"
    );
    assert_eq!(
        row_tags(projected).len(),
        row_tags(headers).iter().filter(|tag| **tag != "DFun").count(),
        "the contract keeps exactly the non-DFun rows"
    );
    for dropped in ["source_hash", "bindings", "unsupported"] {
        assert!(
            projected.get(dropped).is_none(),
            "the contract drops native_module.{dropped}"
        );
    }
    for kept in ["schema", "module", "declarations", "unsupported_headers"] {
        assert!(
            projected.get(kept).is_some(),
            "the contract keeps native_module.{kept}"
        );
    }
    // A header row is kept by tag, not by position, and the primitive split
    // is exercised by a synthetic table because the seed's own table here is
    // all `DFun` rows. `native_wire::split_implementation` plus its
    // `project_primitive` give:
    //   * `DSig` header only;
    //   * `DFun` body only;
    //   * `DWorld` body only;
    //   * a `DPrim` whose every `PrimBody` is verified and justified: header
    //     with each fragment nulled, and the whole original row in the body;
    //   * a `DPrim` with an unverified or unjustified body: header only;
    //   * a `DAttributed` wrapper: projects exactly when its inner row does,
    //     so an attributed `DFun` stays a header.
    let verified_body = serde_json::json!([
        "PrimBody", "llvm", "add i64 %0, %0", false, [],
        ["RewriteTerm", ["EVar", "verify"]], [], []
    ]);
    let unverified_body = serde_json::json!([
        "PrimBody", "llvm", "add i64 %0, %0", true, [],
        ["RewriteTerm", ["EVar", "verify"]], [], []
    ]);
    let unjustified_body = serde_json::json!([
        "PrimBody", "llvm", "add i64 %0, %0", false, [], null, [], []
    ]);
    let synthetic = serde_json::json!({
        "exports": {
            "native_module": {
                "schema": 2,
                "module": "Lib",
                "source_hash": "1",
                "declarations": [
                    ["DSig", "Lib.add", null, ["TFun", ["TArgsEnd"], ["TName", "Int"]]],
                    ["DFun", "Lib.add", []],
                    ["DWorld", "Lib.world", 0, null, ["ELitInt", "1"]],
                    ["DPrim", "Lib.p", null, null, [verified_body.clone()]],
                    ["DPrim", "Lib.q", null, null, [unverified_body]],
                    ["DPrim", "Lib.r", null, null, [unjustified_body]],
                    ["DAttributed", [["mutator"]], ["DFun", "Lib.kept", []]]
                ],
                "bindings": [],
                "unsupported": []
            }
        }
    });
    let projected = &schema12_contract(&synthetic);
    let projected_rows = &projected["exports"]["native_module"]["declarations"];
    assert_eq!(
        row_tags(projected_rows),
        vec!["DSig", "DPrim", "DPrim", "DAttributed"],
        "the header keeps every non-body row, and both unprojectable prims"
    );
    // The projected `DPrim` is the verified one, with its fragment nulled and
    // every other field intact.
    let prim_header = projected_rows
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row_tag(row) == Some("DPrim"))
        .expect("the verified prim keeps a header");
    assert_eq!(prim_header[1], serde_json::json!("Lib.p"));
    assert_eq!(
        prim_header[4][0][2],
        serde_json::Value::Null,
        "the header nulls the target fragment"
    );
    assert_eq!(
        prim_header[4][0][5],
        serde_json::json!(["RewriteTerm", ["EVar", "verify"]]),
        "the header keeps the justification"
    );
    assert_eq!(
        prim_header[4][0].as_array().unwrap().len(),
        8,
        "the header body keeps every field, not a shortened row"
    );
    // The implementation half carries the whole original rows, fragments
    // intact, for `DFun`, `DWorld` and the verified `DPrim`.
    let bodies = body_rows(&synthetic);
    assert_eq!(
        body_tags(&synthetic),
        vec!["DFun".to_string(), "DWorld".to_string(), "DPrim".to_string()],
        "the body holds DFun, DWorld and the whole verified DPrim row"
    );
    assert_eq!(
        bodies[2][1],
        serde_json::json!("Lib.p"),
        "the body keeps the original verified prim row, not the header form"
    );
    assert_eq!(
        bodies[2][4][0][2],
        serde_json::json!("add i64 %0, %0"),
        "the body keeps the target fragment the header nulled"
    );
    // The call summary keeps only its digest, and the digest itself is the
    // FNV of the full summary as the seed wrote it (the seed hashes the full
    // table and records the digest), so a change to the full tables moves the
    // contract through the digest alone.
    let summary = &parsed["call_summary"];
    assert!(summary.is_object(), "Lib publishes a call summary");
    let digest = summary["summary_digest"]
        .as_str()
        .expect("the call summary carries a digest string")
        .to_string();
    let projected_summary = &schema12_contract(&parsed)["call_summary"];
    assert_eq!(
        projected_summary,
        &serde_json::json!({ "summary_digest": digest }),
        "the contract keeps exactly the call-summary digest"
    );
    // `CallSummaryExport::canonicalize_and_digest` hashes the full table while
    // `summary_digest` is still empty, then stores that hash in the field, so
    // the recorded digest is the FNV of the table with `"summary_digest":""`,
    // not of the table as written. A module with no call analysis records an
    // empty digest and never hashed anything, so that case only checks the
    // empty string survives the projection.
    if digest.is_empty() {
        assert_eq!(
            projected_summary["summary_digest"].as_str(),
            Some(""),
            "an unanalysed module keeps its empty digest"
        );
    } else {
        let mut pre_digest = summary.clone();
        pre_digest["summary_digest"] = "".into();
        assert_eq!(
            digest,
            fnv1a64(canonical_json(&pre_digest).as_bytes()).to_string(),
            "the digest is the FNV of the full call summary before the digest was recorded"
        );
    }

    let exp = Expect {
        module: iface.module.clone(),
        source_hash: source_hash.clone(),
        iface_hash: iface.iface_hash(),
        imports: iface.imports.iter().map(|r| r.module.clone()).collect(),
        values: iface.exports.values.iter().map(|v| v.name.clone()).collect(),
        fixities: iface
            .exports
            .fixities
            .iter()
            .map(|f| format!("{} {} {}", f.op, f.assoc, f.prec))
            .collect(),
        contract,
    };
    (artifact, exp)
}

/// One `key value` line of the report.
fn report_field<'a>(report: &'a str, key: &str) -> &'a str {
    for line in report.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            if let Some(value) = rest.strip_prefix(' ') {
                return value;
            }
        }
    }
    panic!("the report has no `{key}` line:\n{report}");
}

/// The contract text the report carries between its markers.
fn report_contract(report: &str) -> &str {
    let after = report
        .split_once("--- contract ---\n")
        .expect("the report marks the contract")
        .1;
    after
        .split_once("--- end ---")
        .expect("the report closes the contract")
        .0
}

// ------------------------------------------------------------------ tests

#[test]
fn the_interface_reader_answers_a_real_artifact() {
    let (artifact, exp) = compiled_artifact();
    let dir = common::project(
        "iface-run",
        &[
            ("cinch/interface.cinch", INTERFACE_SRC),
            ("Main.cinch", RUN_SRC),
        ],
    );
    let inputs = Inputs {
        artifact: artifact.clone(),
        copy: artifact.clone(),
        source: lib_src_src().to_string(),
        sha256: sha256_hex(lib_src_src().as_bytes()),
    };

    // The positive case: every answer holds, and the report says so.
    std::fs::write(dir.join("Main.cinch"), program_of(&exp)).expect("write reader program");
    let exe = common::build(&dir, "Main.cinch", "program").expect("the reader must build");
    write_inputs(&dir, &inputs);
    let (code, report) = run_reader(&dir, &exe);
    assert_eq!(
        code, 0,
        "every answer must hold; exit {code} names the first that did not.\n{report}"
    );
    assert_eq!(report_field(&report, "module"), "Lib");
    assert_eq!(report_field(&report, "schema"), cinch::interface::SCHEMA_VERSION.to_string());
    assert!(
        cinch::interface::SCHEMA_VERSION == 12,
        "this test's independent projection is the schema 12 rule"
    );
    assert_eq!(report_field(&report, "source-hash-recorded"), exp.source_hash);
    assert_eq!(report_field(&report, "source-hash-fnv"), exp.source_hash);
    assert_eq!(report_field(&report, "source-sha256"), inputs.sha256);
    assert_eq!(report_field(&report, "imports"), "2");
    assert_eq!(report_field(&report, "values"), "3");
    assert_eq!(report_field(&report, "fixities"), "1");
    assert_eq!(report_field(&report, "iface-hash"), exp.iface_hash);
    assert_eq!(report_field(&report, "schemes-stable"), "yes");
    for name in &exp.imports {
        assert!(
            report.contains(&common::cinch_corpus::fill(&common::cinch_corpus::source("bootstrap_interface", "the_interface_reader_answers_a_real_artifact"), &[("_n_name", &(name).to_string())])),
            "the report names the import {name}:\n{report}"
        );
    }
    for name in &exp.values {
        assert!(
            report.contains(&format!("value {name} :: ")),
            "the report names the value {name}:\n{report}"
        );
    }
    for row in &exp.fixities {
        assert!(
            report.contains(&format!("fixity {row}\n")),
            "the report carries the fixity row `{row}`:\n{report}"
        );
    }

    // The strongest evidence for the identity rule: the contract text the
    // Cinch reader derived by substitution is byte for byte the text the
    // compiler's own `iface_hash` hashes.
    let derived = report_contract(&report);
    assert_eq!(
        derived.len(),
        exp.contract.len(),
        "the derived contract is the same length"
    );
    assert_eq!(derived, exp.contract, "the derived contract is the compiler's contract");

    // Only outer fields are removed from the identity. Matching keys before
    // and after them, including escaped delimiters in strings, stay intact.
    // The nested objects spell `compiler`, `source_hash` and `units` too, and
    // a projection that rewrote a nested entry would blank them here.
    let mut nested = inputs.clone();
    let mut doc: serde_json::Value = serde_json::from_slice(&artifact).unwrap();
    let nested_fields = serde_json::json!({
        "compiler": "another producer", "source_hash": "inner", "units": ["quoted \"}["]
    });
    doc["aaa"] = nested_fields.clone();
    doc["zzz"] = nested_fields;
    doc["units"] = serde_json::json!(["outer units", {"row": [1, 2]}]);
    nested.artifact = serde_json::to_vec(&doc).unwrap();
    nested.copy = nested.artifact.clone();
    write_inputs(&dir, &nested);
    let (status, report) = run_reader(&dir, &exe);
    assert_eq!(status, 10, "the extra contract fields must change its identity");
    assert_eq!(
        report_contract(&report),
        canonical_json(&schema12_contract(&doc)),
        "the extra outer fields enter the contract, and the nested copies stay as written"
    );
    assert!(
        report_contract(&report).contains("\"source_hash\":\"inner\""),
        "a nested source_hash is part of the contract and is not blanked"
    );

    // Each negative case alters one thing and must name the answer it breaks.
    let mut cases: Vec<(&str, i32, Inputs)> = Vec::new();

    let mut not_json = inputs.clone();
    not_json.artifact = b"this is not a JSON document".to_vec();
    cases.push(("not a JSON document", 1, not_json));

    let mut bad_module = inputs.clone();
    bad_module.artifact = fixed(&bad_module.artifact, "\"module\":\"Lib\"", "\"module\":\"Libx\"");
    cases.push(("a changed module name", 2, bad_module));

    // A schema this reader cannot project is refused by answer 3, not hashed
    // under the wrong rule. 11 sits between the two the reader knows.
    let mut bad_schema = inputs.clone();
    bad_schema.artifact = fixed(&bad_schema.artifact, &format!("\"schema\":{}", cinch::interface::SCHEMA_VERSION), "\"schema\":11");
    cases.push(("an unsupported schema version", 3, bad_schema));

    let mut bad_source = inputs.clone();
    bad_source.source = format!("{LIB_SRC}\n", LIB_SRC = lib_src_src());
    cases.push(("a changed source byte", 4, bad_source));

    let mut bad_name = inputs.clone();
    bad_name.artifact = fixed(&bad_name.artifact, "\"name\":\"add\"", "\"name\":\"addy\"");
    cases.push(("a changed value name", 5, bad_name));

    let mut bad_scheme = inputs.clone();
    bad_scheme.artifact = change_value(&bad_scheme.artifact, "add", |value| value.scheme.clear());
    cases.push(("an emptied scheme text", 6, bad_scheme));

    let mut bad_copy = inputs.clone();
    bad_copy.copy = change_value(&bad_copy.copy, "add", |value| value.scheme = "(Int -> (Int -> Int!))".into());
    cases.push(("a second read with a different scheme", 7, bad_copy));

    let mut bad_import = inputs.clone();
    bad_import.artifact = fixed(&bad_import.artifact, "\"module\":\"Dep\"", "\"module\":\"Depx\"");
    cases.push(("a changed import name", 8, bad_import));

    let mut bad_fixity = inputs.clone();
    bad_fixity.artifact = fixed(&bad_fixity.artifact, "\"prec\":6", "\"prec\":7");
    cases.push(("a changed fixity precedence", 9, bad_fixity));

    let mut bad_arity = inputs.clone();
    bad_arity.artifact = change_value(&bad_arity.artifact, "add", |value| value.arity = 3);
    cases.push(("a changed value arity (only the identity covers it)", 10, bad_arity));

    let mut bad_digest = inputs.clone();
    bad_digest.sha256 = "0".repeat(64);
    cases.push(("a digest the harness got wrong", 11, bad_digest));

    let mut no_compiler = inputs.clone();
    no_compiler.artifact = fixed(&no_compiler.artifact, "\"compiler\"", "\"compilerx\"");
    cases.push(("an artifact without the compiler field", 12, no_compiler));

    for (what, expected, case) in cases {
        write_inputs(&dir, &case);
        let (code, report) = run_reader(&dir, &exe);
        assert_eq!(code, expected, "{what}: the exit code must name the failed answer\n{report}");
    }

    common::cleanup(&dir);
}

/// `bytes` with the first occurrence of `from` replaced by `to`; the case is
/// wrong if the needle is not there exactly once, which also pins the
/// artifact's canonical spelling.
fn fixed(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let text = std::str::from_utf8(bytes).expect("the artifact is UTF-8");
    assert_eq!(text.matches(from).count(), 1, "`{from}` must occur once");
    text.replace(from, to).into_bytes()
}

/// Several exports can share a display scheme or arity, and schema 4
/// also stores a resolved scheme. Mutate the intended exported value
/// without changing an unrelated contract containing the same text.
fn change_value(bytes: &[u8], name: &str, change: impl FnOnce(&mut cinch::interface::ValueExport)) -> Vec<u8> {
    let mut iface = cinch::interface::Iface::from_json(std::str::from_utf8(bytes).unwrap()).unwrap();
    assert_eq!(iface.exports.values.iter().filter(|value| value.name == name).count(), 1);
    change(iface.exports.values.iter_mut().find(|value| value.name == name).unwrap());
    iface.to_json().into_bytes()
}
