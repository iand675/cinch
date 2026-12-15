//! Wave 7B Real Public Corpus Interop & Security Hardening Suite:
//!
//! 1. **HPACK (`http2jp/hpack-test-case`):**
//!    Feeds 128 real story files (1,165 wire header blocks, 11,000+ headers) across
//!    9 real-world encoders (`nghttp2`, `nghttp2-change-table-size`, `nghttp2-16384-4096`,
//!    `go-hpack`, `haskell-http2-linear-huffman`, `node-http2-hpack`, `python-hpack`,
//!    `swift-nio-hpack-huffman`, `swift-nio-hpack-plain-text`) LIVE through compiled
//!    `Net.Http.Hpack.Codec`, asserting 100% header-by-header equality AND live
//!    encode -> decode round-trip equality!
//!
//! 2. **QPACK (`qpackers/qifs`):**
//!    Feeds 28 real offline interop files (`examples.out.220.100.1` + `netbsd` & `fb-req`
//!    across `nghttp3`, `ls-qpack`, `proxygen`, `quinn`, `f5`, `qthingey` — covering
//!    Zero-HOL `0.0.0`, eviction-heavy `256`, and full dynamic `4096` with out-of-order
//!    blocked streams) + 10 RFC 9204 malformed `encoded/errors` fixtures LIVE through
//!    compiled `Net.Http.Qpack.Codec`, asserting 100% exact header-by-header equality
//!    against the source `.qif` files!
//!
//! 3. **HTTP/1.1 (`narfindustries/http-garden` + documented CVEs):**
//!    Feeds 109 real-world request-smuggling, differential parsing, CVE regression
//!    (CVE-2019-16276, CVE-2020-8287, CVE-2022-32213/32214/32215, CVE-2023-30589,
//!    CVE-2023-34188, CVE-2023-40175, CVE-2023-40225, CVE-2023-40518, CVE-2023-47627),
//!    and canonical RFC 9112 vectors from `http1_garden_cves.json` LIVE through compiled
//!    `Net.Http.V1.{Parser,Conn}`!
//!
//! Every compiled Cinch binary is routed through `common::drive_with_profile_opts`
//! (full Rust seed + Stage 3 self-hosted parity) and executed under
//! `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`, asserting `leaked=0`.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

fn corpora_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tooling/conformance/corpora")
}

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-pub-corpus-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_cinch_bin(tag: &str, src: &str) -> (PathBuf, PathBuf) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("corpus-{tag}"));
    let opts = DriverOptions::default();
    let res = common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    );
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("{tag}: build failed:\n{e}");
    }
    (dir, exe)
}

fn run_cinch_driver(tag: &str, exe: &Path, in_path: &Path, out_path: &Path) {
    let out = Command::new(exe)
        .arg(in_path)
        .arg(out_path)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "256M")
        .output()
        .expect("run compiled Cinch corpus driver");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{tag}: driver exited with {:?} (status={})\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code(),
        out.status
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak check (`leaked=0`), got stderr:\n{stderr}"
    );
}

fn decode_hex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0, "odd-length hex string: {s}");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("valid hex byte"))
        .collect()
}

fn put_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn put_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn u8(&mut self) -> u8 {
        let v = self.data[self.pos];
        self.pos += 1;
        v
    }
    fn u32(&mut self) -> u32 {
        let v = u32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        v
    }
    fn u64(&mut self) -> u64 {
        let v = u64::from_le_bytes(self.data[self.pos..self.pos + 8].try_into().unwrap());
        self.pos += 8;
        v
    }
    fn bytes(&mut self, n: usize) -> &'a [u8] {
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        s
    }
}

// =========================================================================
// 1. Official http2jp/hpack-test-case Cross-Implementation Corpus
// =========================================================================

fn hpack_corpus_driver_src() -> &'static str {
    common::cinch_corpus::source("public_corpus_http_hpq", "hpack_corpus_driver")
}

#[test]
fn public_corpus_hpack_http2jp_cross_implementation_interop() {
    let root = corpora_dir().join("hpack_test_case");
    let impls = [
        "nghttp2",
        "nghttp2-change-table-size",
        "nghttp2-16384-4096",
        "go-hpack",
        "haskell-http2-linear-huffman",
        "node-http2-hpack",
        "python-hpack",
        "swift-nio-hpack-huffman",
        "swift-nio-hpack-plain-text",
    ];

    struct StoryCase {
        seqno: u64,
        table_size: Option<u32>,
        wire: Vec<u8>,
        headers: Vec<(Vec<u8>, Vec<u8>)>,
    }
    struct Story {
        label: String,
        alloc_max: u32,
        init_max: u32,
        cases: Vec<StoryCase>,
    }

    let mut stories = Vec::new();
    for imp in impls {
        let dir = root.join(imp);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("story_") && n.ends_with(".json"))
            })
            .collect();
        files.sort();
        assert!(!files.is_empty(), "no stories found in {}", dir.display());
        for path in files {
            let text = std::fs::read_to_string(&path).expect("read story json");
            let doc: Value = serde_json::from_str(&text).expect("parse story json");
            let cases_json = doc["cases"].as_array().expect("cases array");
            let mut cases = Vec::with_capacity(cases_json.len());
            let mut alloc_max: u32 = 4096;
            let mut init_max: u32 = 4096;
            for (idx, cj) in cases_json.iter().enumerate() {
                let seqno = cj["seqno"].as_u64().unwrap_or(idx as u64);
                let ts = cj
                    .get("header_table_size")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);
                if let Some(sz) = ts {
                    if sz > alloc_max {
                        alloc_max = sz;
                    }
                    if idx == 0 {
                        init_max = sz;
                    }
                }
                let wire = decode_hex(cj["wire"].as_str().expect("wire hex"));
                let mut hdrs = Vec::new();
                for hj in cj["headers"].as_array().expect("headers array") {
                    let obj = hj.as_object().expect("header object");
                    assert_eq!(obj.len(), 1);
                    let (k, v) = obj.iter().next().unwrap();
                    hdrs.push((
                        k.as_bytes().to_vec(),
                        v.as_str().expect("header value str").as_bytes().to_vec(),
                    ));
                }
                cases.push(StoryCase {
                    seqno,
                    table_size: ts,
                    wire,
                    headers: hdrs,
                });
            }
            stories.push(Story {
                label: format!("{imp}/{}", path.file_name().unwrap().to_string_lossy()),
                alloc_max,
                init_max,
                cases,
            });
        }
    }

    let mut payload = Vec::new();
    put_u32(&mut payload, stories.len() as u32);
    for st in &stories {
        put_u32(&mut payload, st.alloc_max);
        put_u32(&mut payload, st.init_max);
        put_u32(&mut payload, st.cases.len() as u32);
        for c in &st.cases {
            match c.table_size {
                Some(sz) => {
                    payload.push(1);
                    put_u32(&mut payload, sz);
                }
                None => {
                    payload.push(0);
                    put_u32(&mut payload, 0);
                }
            }
            put_u32(&mut payload, c.wire.len() as u32);
            payload.extend_from_slice(&c.wire);
        }
    }

    let (dir, exe) = build_cinch_bin("hpack-http2jp", hpack_corpus_driver_src());
    let in_path = dir.join("hpack_in.bin");
    let out_path = dir.join("hpack_out.bin");
    std::fs::write(&in_path, &payload).expect("write hpack_in.bin");
    run_cinch_driver("hpack-http2jp", &exe, &in_path, &out_path);

    let out_bytes = std::fs::read(&out_path).expect("read hpack_out.bin");
    let _ = std::fs::remove_dir_all(&dir);

    let mut cur = Cursor::new(&out_bytes);
    let mut total_blocks = 0usize;
    let mut total_headers = 0usize;
    for st in &stories {
        for c in &st.cases {
            let status = cur.u32();
            let rt_ok = cur.u8();
            let hcount = cur.u32() as usize;
            assert_eq!(
                status, 0,
                "{} seqno={}: hpack-decode-block failed with status={status}",
                st.label, c.seqno
            );
            assert_eq!(
                hcount,
                c.headers.len(),
                "{} seqno={}: header count mismatch (got {hcount}, expected {})",
                st.label,
                c.seqno,
                c.headers.len()
            );
            let mut decoded = Vec::with_capacity(hcount);
            for _ in 0..hcount {
                let nlen = cur.u32() as usize;
                let name = cur.bytes(nlen).to_vec();
                let vlen = cur.u32() as usize;
                let val = cur.bytes(vlen).to_vec();
                decoded.push((name, val));
            }
            assert_eq!(
                decoded, c.headers,
                "{} seqno={}: decoded headers mismatch!",
                st.label, c.seqno
            );
            assert_eq!(
                rt_ok, 1,
                "{} seqno={}: live encode -> decode round-trip mismatch!",
                st.label, c.seqno
            );
            total_blocks += 1;
            total_headers += hcount;
        }
    }
    assert_eq!(cur.pos, out_bytes.len(), "unexpected trailing output bytes");
    assert!(total_blocks >= 1100, "expected >= 1100 HPACK blocks, got {total_blocks}");
    eprintln!(
        "[HPACK http2jp corpus] PASS: {} stories, {} wire blocks, {} headers (+ 100% live encode->decode round-trip), leaked=0",
        stories.len(),
        total_blocks,
        total_headers
    );
}

// =========================================================================
// 2. Official qpackers/qifs QPACK Interop Corpus + Malformed Error Vectors
// =========================================================================

fn qpack_corpus_driver_src() -> &'static str {
    common::cinch_corpus::source("public_corpus_http_hpq", "qpack_corpus_driver")
}

fn parse_qif(path: &Path) -> Vec<Vec<(Vec<u8>, Vec<u8>)>> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read QIF {}: {e}", path.display()));
    let mut blocks = Vec::new();
    let mut cur = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        if line.is_empty() {
            if !cur.is_empty() {
                blocks.push(std::mem::take(&mut cur));
            }
        } else {
            let (k, v) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("bad QIF line in {}: {line:?}", path.display()));
            cur.push((k.as_bytes().to_vec(), v.as_bytes().to_vec()));
        }
    }
    if !cur.is_empty() {
        blocks.push(cur);
    }
    blocks
}

fn parse_qifs_encoded(path: &Path) -> Vec<(u64, Vec<u8>)> {
    let data = std::fs::read(path)
        .unwrap_or_else(|e| panic!("read QIFS encoded {}: {e}", path.display()));
    let mut off = 0usize;
    let mut recs = Vec::new();
    while off + 12 <= data.len() {
        let sid = u64::from_be_bytes(data[off..off + 8].try_into().unwrap());
        let len = u32::from_be_bytes(data[off + 8..off + 12].try_into().unwrap()) as usize;
        off += 12;
        assert!(off + len <= data.len(), "truncated record in {}", path.display());
        recs.push((sid, data[off..off + len].to_vec()));
        off += len;
    }
    assert_eq!(off, data.len(), "trailing bytes in {}", path.display());
    recs
}

#[test]
fn public_corpus_qpack_qifs_official_interop_and_errors() {
    let root = corpora_dir().join("qpack_qifs");
    let netbsd_qif = parse_qif(&root.join("qifs/netbsd.qif"));
    let fb_req_qif = parse_qif(&root.join("qifs/fb-req.qif"));
    assert_eq!(netbsd_qif.len(), 18);
    assert_eq!(fb_req_qif.len(), 383);

    // Expected streams for RFC 9204 Appendix B `examples.out.220.100.1`:
    //   stream 4  -> :path: /index.html
    //   stream 8  -> :authority: www.example.com, :path: /sample/path
    //   stream 12 -> :authority: www.example.com, :path: /, custom-key: custom-value
    let mut examples_expected: BTreeMap<u64, Vec<(Vec<u8>, Vec<u8>)>> = BTreeMap::new();
    examples_expected.insert(4, vec![(b":path".to_vec(), b"/index.html".to_vec())]);
    examples_expected.insert(
        8,
        vec![
            (b":authority".to_vec(), b"www.example.com".to_vec()),
            (b":path".to_vec(), b"/sample/path".to_vec()),
        ],
    );
    examples_expected.insert(
        12,
        vec![
            (b":authority".to_vec(), b"www.example.com".to_vec()),
            (b":path".to_vec(), b"/".to_vec()),
            (b"custom-key".to_vec(), b"custom-value".to_vec()),
        ],
    );

    let qif_to_map = |blocks: &[Vec<(Vec<u8>, Vec<u8>)>]| -> BTreeMap<u64, Vec<(Vec<u8>, Vec<u8>)>> {
        blocks
            .iter()
            .enumerate()
            .map(|(i, b)| ((i + 1) as u64, b.clone()))
            .collect()
    };
    let netbsd_map = qif_to_map(&netbsd_qif);
    let fb_req_map = qif_to_map(&fb_req_qif);

    // (relative path, max_table_cap, expected map)
    let interop_specs: Vec<(&str, u32, &BTreeMap<u64, Vec<(Vec<u8>, Vec<u8>)>>)> = vec![
        ("qpack-05/examples/examples.out.220.100.1", 220, &examples_expected),
        // nghttp3
        ("qpack-05/nghttp3/netbsd.out.0.0.0", 0, &netbsd_map),
        ("qpack-05/nghttp3/netbsd.out.256.100.0", 256, &netbsd_map),
        ("qpack-05/nghttp3/netbsd.out.4096.0.0", 4096, &netbsd_map),
        ("qpack-05/nghttp3/netbsd.out.4096.100.0", 4096, &netbsd_map),
        ("qpack-05/nghttp3/fb-req.out.0.0.0", 0, &fb_req_map),
        ("qpack-05/nghttp3/fb-req.out.4096.0.0", 4096, &fb_req_map),
        ("qpack-05/nghttp3/fb-req.out.4096.100.0", 4096, &fb_req_map),
        // ls-qpack
        ("qpack-05/ls-qpack/netbsd.out.0.0.0", 0, &netbsd_map),
        ("qpack-05/ls-qpack/netbsd.out.256.100.0", 256, &netbsd_map),
        ("qpack-05/ls-qpack/netbsd.out.4096.0.0", 4096, &netbsd_map),
        ("qpack-05/ls-qpack/netbsd.out.4096.100.0", 4096, &netbsd_map),
        ("qpack-05/ls-qpack/fb-req.out.0.0.0", 0, &fb_req_map),
        ("qpack-05/ls-qpack/fb-req.out.4096.100.0", 4096, &fb_req_map),
        // proxygen (strict RFC 9204 explicit Set Dynamic Table Capacity + blocked streams)
        ("qpack-05/proxygen/netbsd.out.256.0.0", 256, &netbsd_map),
        ("qpack-05/proxygen/netbsd.out.256.100.0", 256, &netbsd_map),
        ("qpack-05/proxygen/netbsd.out.4096.0.0", 4096, &netbsd_map),
        ("qpack-05/proxygen/netbsd.out.4096.100.0", 4096, &netbsd_map),
        ("qpack-05/proxygen/fb-req.out.4096.0.0", 4096, &fb_req_map),
        ("qpack-05/proxygen/fb-req.out.4096.100.0", 4096, &fb_req_map),
        // quinn
        ("qpack-05/quinn/netbsd.out.0.0.0", 0, &netbsd_map),
        ("qpack-05/quinn/netbsd.out.4096.100.0", 4096, &netbsd_map),
        ("qpack-05/quinn/fb-req.out.0.0.0", 0, &fb_req_map),
        ("qpack-05/quinn/fb-req.out.4096.100.0", 4096, &fb_req_map),
        // f5 & qthingey
        ("qpack-05/f5/netbsd.out.256.0.0", 256, &netbsd_map),
        ("qpack-05/f5/netbsd.out.4096.100.0", 4096, &netbsd_map),
        ("qpack-05/qthingey/netbsd.out.0.0.0", 0, &netbsd_map),
        ("qpack-05/qthingey/netbsd.out.4096.100.0", 4096, &netbsd_map),
    ];

    // Official RFC 9204 malformed vectors from qpackers/qifs/encoded/errors/
    // (err9 and err10 target draft-02's 61-entry 1-indexed static table and are valid in RFC 9204.)
    let error_files = [
        "err1", "err2", "err3", "err4", "err5", "err6", "err7", "err8", "err11", "err12",
    ];

    let mut payload = Vec::new();
    put_u32(&mut payload, interop_specs.len() as u32);
    let err_off_slot = payload.len();
    put_u32(&mut payload, 0); // patched with err_off
    put_u32(&mut payload, error_files.len() as u32);

    let mut expected_stream_counts = Vec::new();
    for (rel, max_cap, _) in &interop_specs {
        let recs = parse_qifs_encoded(&root.join("encoded").join(rel));
        // Detect whether encoder stream already emits RFC 9204 Set Dynamic Table Capacity (`001xxxxx`).
        // In qpack-05 offline interop, proxygen/examples/f5(256) emit it explicitly, while
        // nghttp3/ls-qpack/quinn/qthingey assume initial capacity = max_table_cap per draft-05.
        let first_enc_byte = recs
            .iter()
            .find(|(sid, pl)| *sid == 0 && !pl.is_empty())
            .map(|(_, pl)| pl[0]);
        let has_set_cap = first_enc_byte.is_some_and(|b| (b & 0xE0) == 0x20);
        let preset_cap: u8 = if *max_cap > 0 && !has_set_cap { 1 } else { 0 };

        let hdr_count = recs.iter().filter(|(sid, _)| *sid != 0).count();
        expected_stream_counts.push(hdr_count);

        put_u32(&mut payload, *max_cap);
        payload.push(preset_cap);
        put_u32(&mut payload, recs.len() as u32);
        for (sid, pl) in &recs {
            put_u64(&mut payload, *sid);
            put_u32(&mut payload, pl.len() as u32);
            payload.extend_from_slice(pl);
        }
    }

    let err_off = payload.len() as u32;
    payload[err_off_slot..err_off_slot + 4].copy_from_slice(&err_off.to_le_bytes());

    for ef in &error_files {
        let recs = parse_qifs_encoded(&root.join("encoded/errors").join(ef));
        assert_eq!(recs.len(), 1);
        let (sid, pl) = &recs[0];
        put_u64(&mut payload, *sid);
        put_u32(&mut payload, pl.len() as u32);
        payload.extend_from_slice(pl);
    }

    let (dir, exe) = build_cinch_bin("qpack-qifs", qpack_corpus_driver_src());
    let in_path = dir.join("qpack_in.bin");
    let out_path = dir.join("qpack_out.bin");
    std::fs::write(&in_path, &payload).expect("write qpack_in.bin");
    run_cinch_driver("qpack-qifs", &exe, &in_path, &out_path);

    let out_bytes = std::fs::read(&out_path).expect("read qpack_out.bin");
    let _ = std::fs::remove_dir_all(&dir);

    let mut cur = Cursor::new(&out_bytes);
    let mut total_streams = 0usize;
    let mut total_headers = 0usize;
    for ((rel, max_cap, expected_map), expected_cnt) in
        interop_specs.iter().zip(expected_stream_counts.iter())
    {
        let mut seen = BTreeMap::new();
        for _ in 0..*expected_cnt {
            let sid = cur.u64();
            let err = cur.u8();
            let rt_ok = cur.u8();
            let hcount = cur.u32() as usize;
            assert_eq!(
                err, 0,
                "{rel} (max_cap={max_cap}) stream={sid}: QPACK decode failed with err={err}"
            );
            let mut decoded = Vec::with_capacity(hcount);
            for _ in 0..hcount {
                let nlen = cur.u32() as usize;
                let name = cur.bytes(nlen).to_vec();
                let vlen = cur.u32() as usize;
                let val = cur.bytes(vlen).to_vec();
                decoded.push((name, val));
            }
            if *max_cap == 0 {
                assert_eq!(
                    rt_ok, 1,
                    "{rel} stream={sid}: Zero-HOL encode -> decode round-trip failed!"
                );
            }
            let exp = expected_map.get(&sid).unwrap_or_else(|| {
                panic!("{rel}: unexpected stream_id={sid} not in QIF")
            });
            assert_eq!(
                &decoded, exp,
                "{rel} stream={sid}: header-by-header mismatch!"
            );
            seen.insert(sid, hcount);
            total_streams += 1;
            total_headers += hcount;
        }
        let enc_err = cur.u8();
        let still_blocked = cur.u32();
        assert_eq!(enc_err, 0, "{rel}: encoder stream error={enc_err}");
        assert_eq!(
            still_blocked, 0,
            "{rel}: {still_blocked} streams remained blocked at EOF!"
        );
        assert_eq!(
            seen.len(),
            expected_map.len(),
            "{rel}: decoded stream count mismatch"
        );
    }

    for ef in &error_files {
        let err = cur.u8();
        assert_ne!(
            err, 0,
            "qifs/encoded/errors/{ef}: expected strict RFC 9204 rejection, got qpack-ok!"
        );
    }
    assert_eq!(cur.pos, out_bytes.len(), "unexpected trailing QPACK output bytes");
    assert!(total_streams >= 3500, "expected >= 3500 QPACK streams, got {total_streams}");
    eprintln!(
        "[QPACK QIFS corpus] PASS: {} interop files, {} streams, {} headers + {} RFC 9204 error vectors, leaked=0",
        interop_specs.len(),
        total_streams,
        total_headers,
        error_files.len()
    );
}

// =========================================================================
// 3. Real-World HTTP/1.1 Smuggling & Differential Parsing Corpus
//    (narfindustries/http-garden + Node llhttp / Go / HAProxy / Puma / H2O CVEs)
// =========================================================================

fn http1_corpus_driver_src() -> &'static str {
    common::cinch_corpus::source("public_corpus_http_hpq", "http1_corpus_driver")
}

fn method_name_of_code(code: u8) -> &'static str {
    match code {
        0 => "GET",
        1 => "HEAD",
        2 => "POST",
        3 => "PUT",
        4 => "DELETE",
        5 => "CONNECT",
        6 => "OPTIONS",
        7 => "TRACE",
        8 => "PATCH",
        _ => "CUSTOM",
    }
}

fn version_name_of_code(code: u8) -> &'static str {
    match code {
        0 => "HTTP/1.0",
        1 => "HTTP/1.1",
        _ => "OTHER",
    }
}

#[test]
fn public_corpus_http1_garden_and_cves_live_hardening() {
    let fixture_path = corpora_dir().join("http1_garden_cves.json");
    let text = std::fs::read_to_string(&fixture_path).expect("read http1_garden_cves.json");
    let doc: Value = serde_json::from_str(&text).expect("parse http1_garden_cves.json");
    let vectors = doc["vectors"].as_array().expect("vectors array");
    assert!(vectors.len() >= 100, "expected >= 100 HTTP/1.1 vectors");

    let mut payload = Vec::new();
    put_u32(&mut payload, vectors.len() as u32);
    for v in vectors {
        let scope_code: u8 = match v["scope"].as_str().expect("scope") {
            "request" => 0,
            "chunk_size" => 1,
            "chunk_crlf" => 2,
            "trailers" => 3,
            "conn_stream" => 4,
            other => panic!("unknown scope {other}"),
        };
        let wire = decode_hex(v["wire_hex"].as_str().expect("wire_hex"));
        payload.push(scope_code);
        put_u32(&mut payload, wire.len() as u32);
        payload.extend_from_slice(&wire);
    }

    let (dir, exe) = build_cinch_bin("http1-garden-cves", http1_corpus_driver_src());
    let in_path = dir.join("http1_in.bin");
    let out_path = dir.join("http1_out.bin");
    std::fs::write(&in_path, &payload).expect("write http1_in.bin");
    run_cinch_driver("http1-garden-cves", &exe, &in_path, &out_path);

    let out_bytes = std::fs::read(&out_path).expect("read http1_out.bin");
    let _ = std::fs::remove_dir_all(&dir);

    let mut cur = Cursor::new(&out_bytes);
    let mut rejected = 0usize;
    let mut accepted = 0usize;
    let mut failures: Vec<String> = Vec::new();

    for v in vectors {
        let id = v["id"].as_str().unwrap();
        let source = v["source"].as_str().unwrap();
        let scope = v["scope"].as_str().unwrap();
        let expected = v["expected"].as_str().unwrap();
        let display = v["wire_display"].as_str().unwrap();

        match scope {
            "request" => {
                let status = cur.u8();
                if status == 0 {
                    let method = method_name_of_code(cur.u8());
                    let version = version_name_of_code(cur.u8());
                    let hdr_cnt = u16::from_le_bytes([cur.u8(), cur.u8()]);
                    let flags = cur.u32();
                    let body_len = cur.u64();
                    let plen = cur.u32() as usize;
                    let path = String::from_utf8_lossy(cur.bytes(plen)).into_owned();
                    let qlen = cur.u32() as usize;
                    let query = String::from_utf8_lossy(cur.bytes(qlen)).into_owned();
                    let is_chunked = (flags & 2) != 0; // req-flag-chunked = 2

                    if expected == "reject" {
                        failures.push(format!(
                            "FAIL [{id}] ({source}): expected REJECT, got H1Ok (method={method} ver={version} path={path:?} cl={body_len} chunked={is_chunked}) wire={display}"
                        ));
                    } else {
                        accepted += 1;
                        if let Some(can) = v.get("canonical") {
                            if let Some(m) = can.get("method").and_then(|x| x.as_str()) {
                                if m != method {
                                    failures.push(format!("FAIL [{id}]: method got {method}, want {m}"));
                                }
                            }
                            if let Some(ver) = can.get("version").and_then(|x| x.as_str()) {
                                if ver != version {
                                    failures.push(format!("FAIL [{id}]: version got {version}, want {ver}"));
                                }
                            }
                            if let Some(p) = can.get("path").and_then(|x| x.as_str()) {
                                if p != path {
                                    failures.push(format!("FAIL [{id}]: path got {path:?}, want {p:?}"));
                                }
                            }
                            if let Some(q) = can.get("query").and_then(|x| x.as_str()) {
                                if q != query {
                                    failures.push(format!("FAIL [{id}]: query got {query:?}, want {q:?}"));
                                }
                            }
                            if let Some(bl) = can.get("body_len").and_then(|x| x.as_u64()) {
                                if bl != body_len {
                                    failures.push(format!("FAIL [{id}]: body_len got {body_len}, want {bl}"));
                                }
                            }
                            if let Some(ch) = can.get("is_chunked").and_then(|x| x.as_bool()) {
                                if ch != is_chunked {
                                    failures.push(format!("FAIL [{id}]: is_chunked got {is_chunked}, want {ch}"));
                                }
                            }
                            if let Some(hc) = can.get("header_count").and_then(|x| x.as_u64()) {
                                if hc != hdr_cnt as u64 {
                                    failures.push(format!("FAIL [{id}]: header_count got {hdr_cnt}, want {hc}"));
                                }
                            }
                        }
                    }
                } else if expected == "accept" {
                    failures.push(format!(
                        "FAIL [{id}] ({source}): expected ACCEPT, got err status={status} wire={display}"
                    ));
                } else if status < 2 {
                    failures.push(format!(
                        "FAIL [{id}] ({source}): expected hard error (>=2), got status={status} (NeedMore!) wire={display}"
                    ));
                } else {
                    rejected += 1;
                }
            }
            "chunk_size" => {
                let status = cur.u8();
                let sz = cur.u64();
                if expected == "reject" {
                    if status < 2 {
                        failures.push(format!(
                            "FAIL [{id}] ({source}): expected REJECT (>=2), got status={status} size={sz} wire={display}"
                        ));
                    } else {
                        rejected += 1;
                    }
                } else if status != 0 {
                    failures.push(format!(
                        "FAIL [{id}] ({source}): expected ACCEPT, got status={status}"
                    ));
                } else {
                    accepted += 1;
                }
            }
            "chunk_crlf" | "trailers" => {
                let status = cur.u8();
                if expected == "reject" {
                    if status < 2 {
                        failures.push(format!(
                            "FAIL [{id}] ({source}): expected REJECT (>=2), got status={status} wire={display}"
                        ));
                    } else {
                        rejected += 1;
                    }
                } else if status != 0 {
                    failures.push(format!(
                        "FAIL [{id}] ({source}): expected ACCEPT, got status={status}"
                    ));
                } else {
                    accepted += 1;
                }
            }
            "conn_stream" => {
                let conn_state = cur.u8();
                let last_err = cur.u8();
                let reqs_parsed = cur.u32();
                let blen = cur.u32() as usize;
                let body = cur.bytes(blen);
                if expected == "reject" {
                    // h1-state-protocol-error == 8
                    if conn_state != 8 || last_err < 2 {
                        failures.push(format!(
                            "FAIL [{id}] ({source}): expected ProtocolError(8), got state={conn_state} err={last_err} reqs={reqs_parsed}"
                        ));
                    } else {
                        rejected += 1;
                    }
                } else {
                    if conn_state == 8 {
                        failures.push(format!(
                            "FAIL [{id}] ({source}): expected ACCEPT conn_stream, got ProtocolError err={last_err}"
                        ));
                    } else {
                        accepted += 1;
                        if let Some(can) = v.get("canonical") {
                            if let Some(exp_reqs) = can.get("requests_parsed").and_then(|x| x.as_u64()) {
                                if exp_reqs != reqs_parsed as u64 {
                                    failures.push(format!(
                                        "FAIL [{id}]: requests_parsed got {reqs_parsed}, want {exp_reqs}"
                                    ));
                                }
                            }
                            if let Some(exp_hex) = can.get("body_hex").and_then(|x| x.as_str()) {
                                let exp_body = decode_hex(exp_hex);
                                if body != exp_body.as_slice() {
                                    failures.push(format!(
                                        "FAIL [{id}]: body mismatch got {:?}, want {:?}",
                                        String::from_utf8_lossy(body),
                                        String::from_utf8_lossy(&exp_body)
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            other => panic!("unexpected scope {other}"),
        }
    }

    assert_eq!(cur.pos, out_bytes.len(), "unexpected trailing HTTP/1.1 output bytes");
    assert!(
        failures.is_empty(),
        "HTTP/1.1 Garden/CVE corpus found {} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    eprintln!(
        "[HTTP/1.1 Garden + CVEs corpus] PASS: {} vectors ({} strictly rejected, {} canonical accepted), leaked=0",
        vectors.len(),
        rejected,
        accepted
    );
}
