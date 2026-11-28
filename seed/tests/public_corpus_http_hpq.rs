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

const HPACK_CORPUS_DRIVER: &str = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Core
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Effect.Process
  import Engine.Types
  import Net.Http.Types
  import Net.Http.Hpack.StaticTable
  import Net.Http.Hpack.Huffman
  import Net.Http.Hpack.Codec
  import Prim.Atomic
  import Prim.Sys

  read-loop :: forall r. using (io :: Io r) => I64 -> Bytes -> I64 -> I64 ->{IO r} Bool
  read-loop fd buf pos total =
    if pos >= total then True
    else
      case sys-read fd buf pos (wrapping-sub-i64 total pos) of
        Err _ -> False
        Ok 0 -> False
        Ok n -> read-loop fd buf (wrapping-add-i64 pos n) total

  read-file-bytes :: forall r. using (io :: Io r) => String ->{IO r} Option Bytes
  read-file-bytes path =
    case sys-open-read path of
      Err _ -> None
      Ok fd ->
        case sys-lseek fd 0 sys-seek-end of
          Err _ -> case sys-close fd of _ -> None
          Ok sz ->
            if sz < 0 then case sys-close fd of _ -> None
            else
              let buf = bytes-new (nat-from-i64 sz) in
              case sys-lseek fd 0 sys-seek-set of
                Err _ -> case sys-close fd of _ -> None
                Ok _ ->
                  let ok = read-loop fd buf 0 sz in
                  case sys-close fd of
                    _ -> if ok then Some buf else None

  write-loop :: forall r. using (io :: Io r) => I64 -> Bytes -> I64 -> I64 ->{IO r} Bool
  write-loop fd buf pos total =
    if pos >= total then True
    else
      case sys-write fd buf pos (wrapping-sub-i64 total pos) of
        Err _ -> False
        Ok 0 -> False
        Ok n -> write-loop fd buf (wrapping-add-i64 pos n) total

  write-file-dma :: forall r. using (io :: Io r) => String -> I64 -> U32 ->{IO r, MVar} Bool
  write-file-dma path src len =
    let n = u32-to-nat len in
    let b = bytes-new n in
    let _ = copy-dma (bytes-data b) src len in
    let _keep = bytes-len-i64 b in
    case sys-create path of
      Err _ -> False
      Ok fd ->
        let ok = write-loop fd b 0 (nat-to-i64 n) in
        case sys-close fd of _ -> ok

  copy-dma :: I64 -> I64 -> U32 ->{MVar} Unit
  copy-dma dst src rem =
    if ge-u32 rem 8 then
      let _ = raw-store-u64 dst (raw-load-u64 src) in
      copy-dma (wrapping-add-i64 dst 8) (wrapping-add-i64 src 8) (wrapping-sub-u32 rem 8)
    else if gt-u32 rem 0 then
      let _ = raw-store-u8 dst (raw-load-u8 src) in
      copy-dma (wrapping-add-i64 dst 1) (wrapping-add-i64 src 1) (wrapping-sub-u32 rem 1)
    else ()

  mem-eq :: I64 -> I64 -> U32 ->{MVar} Bool
  mem-eq a b rem =
    if eq-u32 rem 0 then True
    else if eq-u8 (raw-load-u8 a) (raw-load-u8 b) then
      mem-eq (wrapping-add-i64 a 1) (wrapping-add-i64 b 1) (wrapping-sub-u32 rem 1)
    else False

  load-u32-le :: I64 -> U32 ->{MVar} U32
  load-u32-le base off = raw-load-u32 (wrapping-add-i64 base (u32-to-i64 off))

  load-u8-at :: I64 -> U32 ->{MVar} U8
  load-u8-at base off = raw-load-u8 (wrapping-add-i64 base (u32-to-i64 off))

  out-u8 :: I64 -> U32 -> U8 ->{MVar} U32
  out-u8 base pos v =
    let _ = raw-store-u8 (wrapping-add-i64 base (u32-to-i64 pos)) v in
    wrapping-add-u32 pos 1

  out-u32 :: I64 -> U32 -> U32 ->{MVar} U32
  out-u32 base pos v =
    let _ = raw-store-u32 (wrapping-add-i64 base (u32-to-i64 pos)) v in
    wrapping-add-u32 pos 4

  out-bytes :: I64 -> U32 -> I64 -> U32 ->{MVar} U32
  out-bytes base pos src len =
    let _ = copy-dma (wrapping-add-i64 base (u32-to-i64 pos)) src len in
    wrapping-add-u32 pos len

  -- Re-encode decoded headers using live HpackEncoder (auto mode)
  reencode-loop :: HpackEncoder -> I64 -> I64 -> U32 -> U32 -> I64 -> U32 -> U32 ->{MVar} HpackWriteResult
  reencode-loop enc hdrs txt i count wire-out pos cap =
    if ge-u32 i count then HpackWriteResult hpack-ok pos
    else
      let h = hpack-header-read-at hdrs i in
      let nptr = wrapping-add-i64 txt (u32-to-i64 h.hh-name-off) in
      let vptr = wrapping-add-i64 txt (u32-to-i64 h.hh-val-off) in
      let wr = hpack-encode-header-with-mode enc hpack-mode-auto nptr h.hh-name-len vptr h.hh-val-len wire-out pos cap in
      if ne-u32 wr.hw-status hpack-ok then wr
      else reencode-loop enc hdrs txt (wrapping-add-u32 i 1) count wire-out wr.hw-next-pos cap

  -- Verify round-trip decoded headers match original decoded headers byte-for-byte
  hdrs-match-loop :: I64 -> I64 -> I64 -> I64 -> U32 -> U32 ->{MVar} Bool
  hdrs-match-loop h1 t1 h2 t2 i count =
    if ge-u32 i count then True
    else
      let a = hpack-header-read-at h1 i in
      let b = hpack-header-read-at h2 i in
      if ne-u32 a.hh-name-len b.hh-name-len || ne-u32 a.hh-val-len b.hh-val-len then False
      else
        let n-ok = mem-eq (wrapping-add-i64 t1 (u32-to-i64 a.hh-name-off)) (wrapping-add-i64 t2 (u32-to-i64 b.hh-name-off)) a.hh-name-len in
        let v-ok = mem-eq (wrapping-add-i64 t1 (u32-to-i64 a.hh-val-off)) (wrapping-add-i64 t2 (u32-to-i64 b.hh-val-off)) a.hh-val-len in
        if n-ok && v-ok then hdrs-match-loop h1 t1 h2 t2 (wrapping-add-u32 i 1) count
        else False

  -- Emit decoded headers into output DMA buffer
  emit-hdrs :: I64 -> I64 -> U32 -> U32 -> I64 -> U32 ->{MVar} U32
  emit-hdrs hdrs txt i count out-dma out-pos =
    if ge-u32 i count then out-pos
    else
      let h = hpack-header-read-at hdrs i in
      let p1 = out-u32 out-dma out-pos h.hh-name-len in
      let p2 = out-bytes out-dma p1 (wrapping-add-i64 txt (u32-to-i64 h.hh-name-off)) h.hh-name-len in
      let p3 = out-u32 out-dma p2 h.hh-val-len in
      let p4 = out-bytes out-dma p3 (wrapping-add-i64 txt (u32-to-i64 h.hh-val-off)) h.hh-val-len in
      emit-hdrs hdrs txt (wrapping-add-u32 i 1) count out-dma p4

  -- Process all cases of one story, returning packed (in-pos << 32 | out-pos)
  run-cases
    :: HpackDecoder -> HpackEncoder -> HpackDecoder
    -> I64 -> U32 -> U32 -> U32
    -> I64 -> I64 -> U32
    ->{MVar} U64
  run-cases dec rt-enc rt-dec in-ptr in-pos ci ccount scratch out-dma out-pos =
    if ge-u32 ci ccount then
      bit-or-u64 (wrapping-shl-u64 (u32-to-u64 in-pos) 32) (u32-to-u64 out-pos)
    else
      let has-ts = load-u8-at in-ptr in-pos in
      let new-ts = load-u32-le in-ptr (wrapping-add-u32 in-pos 1) in
      let wlen = load-u32-le in-ptr (wrapping-add-u32 in-pos 5) in
      let woff = wrapping-add-u32 in-pos 9 in
      let next-in = wrapping-add-u32 woff wlen in
      let _ts = (
        if ne-u8 has-ts 0 then
          let _1 = hpack-decoder-set-protocol-max-size dec new-ts in
          let _2 = hpack-encoder-set-max-table-size rt-enc new-ts in
          let _3 = hpack-decoder-set-protocol-max-size rt-dec new-ts in
          ()
        else ()) in
      -- Scratch layout (128 KiB):
      --   +0     : hdrs (256 * 20B = 5120B)
      --   +8192  : text (32 KiB)
      --   +40960 : rt-wire (32 KiB)
      --   +73728 : rt-hdrs (256 * 20B = 5120B)
      --   +81920 : rt-text (32 KiB)
      let hdrs = scratch in
      let text = wrapping-add-i64 scratch 8192 in
      let rt-wire = wrapping-add-i64 scratch 40960 in
      let rt-hdrs = wrapping-add-i64 scratch 73728 in
      let rt-text = wrapping-add-i64 scratch 81920 in
      let dr = hpack-decode-block dec (wrapping-add-i64 in-ptr (u32-to-i64 woff)) wlen hdrs 256 text 32768 in
      let rt-ok = (
        if ne-u32 dr.hd-status hpack-ok then (0 :: U8)
        else
          let re = reencode-loop rt-enc hdrs text 0 dr.hd-header-count rt-wire 0 32768 in
          if ne-u32 re.hw-status hpack-ok then 0
          else
            let rd = hpack-decode-block rt-dec rt-wire re.hw-next-pos rt-hdrs 256 rt-text 32768 in
            if ne-u32 rd.hd-status hpack-ok || ne-u32 rd.hd-header-count dr.hd-header-count then 0
            else if hdrs-match-loop hdrs text rt-hdrs rt-text 0 dr.hd-header-count then 1
            else 0) in
      let p1 = out-u32 out-dma out-pos dr.hd-status in
      let p2 = out-u8 out-dma p1 rt-ok in
      let p3 = out-u32 out-dma p2 dr.hd-header-count in
      let p4 = (
        if eq-u32 dr.hd-status hpack-ok then emit-hdrs hdrs text 0 dr.hd-header-count out-dma p3
        else p3) in
      run-cases dec rt-enc rt-dec in-ptr next-in (wrapping-add-u32 ci 1) ccount scratch out-dma p4

  run-stories :: HpackHuffmanTable -> I64 -> U32 -> U32 -> U32 -> I64 -> I64 -> U32 ->{IO, MVar} U32
  run-stories huff in-ptr in-pos si scount scratch out-dma out-pos =
    if ge-u32 si scount then out-pos
    else
      let alloc-max = load-u32-le in-ptr in-pos in
      let init-max = load-u32-le in-ptr (wrapping-add-u32 in-pos 4) in
      let ccount = load-u32-le in-ptr (wrapping-add-u32 in-pos 8) in
      let dec = hpack-decoder-new-with-huff alloc-max huff in
      let rt-enc = hpack-encoder-new-with-huff alloc-max hpack-str-auto huff in
      let rt-dec = hpack-decoder-new-with-huff alloc-max huff in
      let _s1 = hpack-decoder-set-protocol-max-size dec init-max in
      let _s2 = hpack-encoder-set-max-table-size rt-enc init-max in
      let _s3 = hpack-decoder-set-protocol-max-size rt-dec init-max in
      let packed = run-cases dec rt-enc rt-dec in-ptr (wrapping-add-u32 in-pos 12) 0 ccount scratch out-dma out-pos in
      let next-in = wrapping-u64-to-u32 (wrapping-shr-u64 packed 32) in
      let next-out = wrapping-u64-to-u32 packed in
      let _d1 = hpack-decoder-destroy dec in
      let _d2 = hpack-encoder-destroy rt-enc in
      let _d3 = hpack-decoder-destroy rt-dec in
      run-stories huff in-ptr next-in (wrapping-add-u32 si 1) scount scratch out-dma next-out

  main :: Unit ->{IO, IO r, MVar} Int
  main _ = with (io = newIO ()) in
    case process-args () of
      Err _ -> 1
      Ok args ->
        case args of
          Cons in-path (Cons out-path _) ->
            case read-file-bytes in-path of
              None -> 2
              Some in-bytes ->
                let huff = hpack-huffman-table-new () in
                if not (hpack-huffman-table-valid huff) then 3
                else
                  let scratch-u64 = engine-dma-alloc 131072 4096 in
                  let out-u64 = engine-dma-alloc 4194304 4096 in
                  if eq-u64 scratch-u64 0 || eq-u64 out-u64 0 then
                    let _ = hpack-huffman-table-destroy huff in 4
                  else
                    let in-ptr = bytes-data in-bytes in
                    let scount = load-u32-le in-ptr 0 in
                    let out-len = run-stories huff in-ptr 4 0 scount (wrapping-u64-to-i64 scratch-u64) (wrapping-u64-to-i64 out-u64) 0 in
                    let _keep = bytes-len-i64 in-bytes in
                    let ok = write-file-dma out-path (wrapping-u64-to-i64 out-u64) out-len in
                    let _f1 = engine-dma-free scratch-u64 131072 in
                    let _f2 = engine-dma-free out-u64 4194304 in
                    let _fh = hpack-huffman-table-destroy huff in
                    if ok then 0 else 5
          _ -> 6
"#;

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

    let (dir, exe) = build_cinch_bin("hpack-http2jp", HPACK_CORPUS_DRIVER);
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

const QPACK_CORPUS_DRIVER: &str = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Core
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Effect.Process
  import Engine.Types
  import Net.Http.Types
  import Net.Http.Qpack.StaticTable
  import Net.Http.Qpack.Codec
  import Prim.Atomic
  import Prim.Sys

  read-loop :: forall r. using (io :: Io r) => I64 -> Bytes -> I64 -> I64 ->{IO r} Bool
  read-loop fd buf pos total =
    if pos >= total then True
    else
      case sys-read fd buf pos (wrapping-sub-i64 total pos) of
        Err _ -> False
        Ok 0 -> False
        Ok n -> read-loop fd buf (wrapping-add-i64 pos n) total

  read-file-bytes :: forall r. using (io :: Io r) => String ->{IO r} Option Bytes
  read-file-bytes path =
    case sys-open-read path of
      Err _ -> None
      Ok fd ->
        case sys-lseek fd 0 sys-seek-end of
          Err _ -> case sys-close fd of _ -> None
          Ok sz ->
            if sz < 0 then case sys-close fd of _ -> None
            else
              let buf = bytes-new (nat-from-i64 sz) in
              case sys-lseek fd 0 sys-seek-set of
                Err _ -> case sys-close fd of _ -> None
                Ok _ ->
                  let ok = read-loop fd buf 0 sz in
                  case sys-close fd of
                    _ -> if ok then Some buf else None

  write-loop :: forall r. using (io :: Io r) => I64 -> Bytes -> I64 -> I64 ->{IO r} Bool
  write-loop fd buf pos total =
    if pos >= total then True
    else
      case sys-write fd buf pos (wrapping-sub-i64 total pos) of
        Err _ -> False
        Ok 0 -> False
        Ok n -> write-loop fd buf (wrapping-add-i64 pos n) total

  write-file-dma :: forall r. using (io :: Io r) => String -> I64 -> U32 ->{IO r, MVar} Bool
  write-file-dma path src len =
    let n = u32-to-nat len in
    let b = bytes-new n in
    let _ = copy-dma (bytes-data b) src len in
    let _keep = bytes-len-i64 b in
    case sys-create path of
      Err _ -> False
      Ok fd ->
        let ok = write-loop fd b 0 (nat-to-i64 n) in
        case sys-close fd of _ -> ok

  copy-dma :: I64 -> I64 -> U32 ->{MVar} Unit
  copy-dma dst src rem =
    if ge-u32 rem 8 then
      let _ = raw-store-u64 dst (raw-load-u64 src) in
      copy-dma (wrapping-add-i64 dst 8) (wrapping-add-i64 src 8) (wrapping-sub-u32 rem 8)
    else if gt-u32 rem 0 then
      let _ = raw-store-u8 dst (raw-load-u8 src) in
      copy-dma (wrapping-add-i64 dst 1) (wrapping-add-i64 src 1) (wrapping-sub-u32 rem 1)
    else ()

  mem-eq :: I64 -> I64 -> U32 ->{MVar} Bool
  mem-eq a b rem =
    if eq-u32 rem 0 then True
    else if eq-u8 (raw-load-u8 a) (raw-load-u8 b) then
      mem-eq (wrapping-add-i64 a 1) (wrapping-add-i64 b 1) (wrapping-sub-u32 rem 1)
    else False

  load-u8-at :: I64 -> U32 ->{MVar} U8
  load-u8-at base off = raw-load-u8 (wrapping-add-i64 base (u32-to-i64 off))

  load-u32-le :: I64 -> U32 ->{MVar} U32
  load-u32-le base off = raw-load-u32 (wrapping-add-i64 base (u32-to-i64 off))

  load-u64-le :: I64 -> U32 ->{MVar} U64
  load-u64-le base off = raw-load-u64 (wrapping-add-i64 base (u32-to-i64 off))

  out-u8 :: I64 -> U32 -> U8 ->{MVar} U32
  out-u8 base pos v =
    let _ = raw-store-u8 (wrapping-add-i64 base (u32-to-i64 pos)) v in
    wrapping-add-u32 pos 1

  out-u32 :: I64 -> U32 -> U32 ->{MVar} U32
  out-u32 base pos v =
    let _ = raw-store-u32 (wrapping-add-i64 base (u32-to-i64 pos)) v in
    wrapping-add-u32 pos 4

  out-u64 :: I64 -> U32 -> U64 ->{MVar} U32
  out-u64 base pos v =
    let _ = raw-store-u64 (wrapping-add-i64 base (u32-to-i64 pos)) v in
    wrapping-add-u32 pos 8

  out-bytes :: I64 -> U32 -> I64 -> U32 ->{MVar} U32
  out-bytes base pos src len =
    let _ = copy-dma (wrapping-add-i64 base (u32-to-i64 pos)) src len in
    wrapping-add-u32 pos len

  emit-pairs :: I64 -> I64 -> U32 -> U32 -> I64 -> U32 ->{MVar} U32
  emit-pairs pairs txt i count out-dma out-pos =
    if ge-u32 i count then out-pos
    else
      let hp = qpack-pair-load pairs i in
      let p1 = out-u32 out-dma out-pos hp.hp-name-len in
      let p2 = out-bytes out-dma p1 (wrapping-add-i64 txt (u32-to-i64 hp.hp-name-off)) hp.hp-name-len in
      let p3 = out-u32 out-dma p2 hp.hp-val-len in
      let p4 = out-bytes out-dma p3 (wrapping-add-i64 txt (u32-to-i64 hp.hp-val-off)) hp.hp-val-len in
      emit-pairs pairs txt (wrapping-add-u32 i 1) count out-dma p4

  pairs-match :: I64 -> I64 -> I64 -> I64 -> U32 -> U32 ->{MVar} Bool
  pairs-match p1 t1 p2 t2 i count =
    if ge-u32 i count then True
    else
      let a = qpack-pair-load p1 i in
      let b = qpack-pair-load p2 i in
      if ne-u32 a.hp-name-len b.hp-name-len || ne-u32 a.hp-val-len b.hp-val-len then False
      else
        let n-ok = mem-eq (wrapping-add-i64 t1 (u32-to-i64 a.hp-name-off)) (wrapping-add-i64 t2 (u32-to-i64 b.hp-name-off)) a.hp-name-len in
        let v-ok = mem-eq (wrapping-add-i64 t1 (u32-to-i64 a.hp-val-off)) (wrapping-add-i64 t2 (u32-to-i64 b.hp-val-off)) a.hp-val-len in
        if n-ok && v-ok then pairs-match p1 t1 p2 t2 (wrapping-add-u32 i 1) count
        else False

  -- Scratch DMA layout (256 KiB):
  --   +0      : txt (64 KiB)
  --   +65536  : pairs (512 * 20B = 10240B)
  --   +81920  : rt-wire (32 KiB)
  --   +114688 : rt-txt (64 KiB)
  --   +180224 : rt-pairs (512 * 20B = 10240B)
  --   +196608 : blocked-queue (512 * 24B = 12288B): [sid: u64, off: u32, len: u32, done: u32, pad: u32]

  bq-store :: I64 -> U32 -> U64 -> U32 -> U32 ->{MVar} Unit
  bq-store bq idx sid off len =
    let p = wrapping-add-i64 bq (wrapping-mul-i64 (u32-to-i64 idx) 24) in
    let _0 = raw-store-u64 p sid in
    let _1 = raw-store-u32 (wrapping-add-i64 p 8) off in
    let _2 = raw-store-u32 (wrapping-add-i64 p 12) len in
    raw-store-u32 (wrapping-add-i64 p 16) 0

  -- Try decoding any pending blocked streams now that encoder stream advanced.
  -- Returns updated out-pos.
  drain-blocked :: QpackDynamicTable -> I64 -> I64 -> U32 -> U32 -> I64 -> I64 -> U32 ->{MVar} U32
  drain-blocked tbl in-ptr bq i bcount scratch out-dma out-pos =
    if ge-u32 i bcount then out-pos
    else
      let p = wrapping-add-i64 bq (wrapping-mul-i64 (u32-to-i64 i) 24) in
      let done = raw-load-u32 (wrapping-add-i64 p 16) in
      if ne-u32 done 0 then
        drain-blocked tbl in-ptr bq (wrapping-add-u32 i 1) bcount scratch out-dma out-pos
      else
        let sid = raw-load-u64 p in
        let off = raw-load-u32 (wrapping-add-i64 p 8) in
        let len = raw-load-u32 (wrapping-add-i64 p 12) in
        let txt = scratch in
        let pairs = wrapping-add-i64 scratch 65536 in
        let dr = qpack-decode-section tbl (wrapping-add-i64 in-ptr (u32-to-i64 off)) len txt 65536 pairs 512 in
        if eq-u8 dr.qd-err qpack-err-blocked then
          drain-blocked tbl in-ptr bq (wrapping-add-u32 i 1) bcount scratch out-dma out-pos
        else
          let _m = raw-store-u32 (wrapping-add-i64 p 16) 1 in
          let _a = if eq-u8 dr.qd-err qpack-ok && gt-u64 dr.qd-req-insert-count 0 then qpack-table-ack-ric tbl dr.qd-req-insert-count else qpack-ok in
          let p1 = out-u64 out-dma out-pos sid in
          let p2 = out-u8 out-dma p1 dr.qd-err in
          let p3 = out-u8 out-dma p2 1 in
          let p4 = out-u32 out-dma p3 dr.qd-header-count in
          let p5 = if eq-u8 dr.qd-err qpack-ok then emit-pairs pairs txt 0 dr.qd-header-count out-dma p4 else p4 in
          drain-blocked tbl in-ptr bq (wrapping-add-u32 i 1) bcount scratch out-dma p5

  -- Count still-undone blocked streams
  count-undone :: I64 -> U32 -> U32 -> U32 ->{MVar} U32
  count-undone bq i bcount acc =
    if ge-u32 i bcount then acc
    else
      let p = wrapping-add-i64 bq (wrapping-mul-i64 (u32-to-i64 i) 24) in
      let done = raw-load-u32 (wrapping-add-i64 p 16) in
      let next-acc = if eq-u32 done 0 then wrapping-add-u32 acc 1 else acc in
      count-undone bq (wrapping-add-u32 i 1) bcount next-acc

  -- Zero-HOL file loop (`max_table_cap == 0`): decodes via `qpack-decode-section-zero-hol`
  -- AND re-encodes via `qpack-encode-section-zero-hol` + decodes back!
  run-zero-hol-recs :: I64 -> U32 -> U32 -> U32 -> I64 -> I64 -> U32 ->{MVar} U64
  run-zero-hol-recs in-ptr in-pos ri rcount scratch out-dma out-pos =
    if ge-u32 ri rcount then
      bit-or-u64 (wrapping-shl-u64 (u32-to-u64 in-pos) 32) (u32-to-u64 out-pos)
    else
      let sid = load-u64-le in-ptr in-pos in
      let len = load-u32-le in-ptr (wrapping-add-u32 in-pos 8) in
      let off = wrapping-add-u32 in-pos 12 in
      let next-in = wrapping-add-u32 off len in
      if eq-u64 sid 0 then
        -- Encoder stream record on max_cap==0: skip (errors tested separately)
        run-zero-hol-recs in-ptr next-in (wrapping-add-u32 ri 1) rcount scratch out-dma out-pos
      else
        let txt = scratch in
        let pairs = wrapping-add-i64 scratch 65536 in
        let rt-wire = wrapping-add-i64 scratch 81920 in
        let rt-txt = wrapping-add-i64 scratch 114688 in
        let rt-pairs = wrapping-add-i64 scratch 180224 in
        let dr = qpack-decode-section-zero-hol (wrapping-add-i64 in-ptr (u32-to-i64 off)) len txt 65536 pairs 512 in
        let rt-ok = (
          if ne-u8 dr.qd-err qpack-ok then (0 :: U8)
          else
            let er = qpack-encode-section-zero-hol pairs dr.qd-header-count txt qpack-huff-auto rt-wire 32768 in
            if ne-u8 er.qe-err qpack-ok then 0
            else
              let dr2 = qpack-decode-section-zero-hol rt-wire er.qe-written rt-txt 65536 rt-pairs 512 in
              if ne-u8 dr2.qd-err qpack-ok || ne-u32 dr2.qd-header-count dr.qd-header-count then 0
              else if pairs-match pairs txt rt-pairs rt-txt 0 dr.qd-header-count then 1
              else 0) in
        let p1 = out-u64 out-dma out-pos sid in
        let p2 = out-u8 out-dma p1 dr.qd-err in
        let p3 = out-u8 out-dma p2 rt-ok in
        let p4 = out-u32 out-dma p3 dr.qd-header-count in
        let p5 = if eq-u8 dr.qd-err qpack-ok then emit-pairs pairs txt 0 dr.qd-header-count out-dma p4 else p4 in
        run-zero-hol-recs in-ptr next-in (wrapping-add-u32 ri 1) rcount scratch out-dma p5

  -- Dynamic-table file loop with blocked-stream queue
  run-dyn-recs :: QpackDynamicTable -> I64 -> U32 -> U32 -> U32 -> I64 -> U32 -> I64 -> U32 -> U8 ->{MVar} U64
  run-dyn-recs tbl in-ptr in-pos ri rcount scratch bcount out-dma out-pos enc-err =
    if ge-u32 ri rcount then
      let bq = wrapping-add-i64 scratch 196608 in
      let still = count-undone bq 0 bcount 0 in
      let p1 = out-u8 out-dma out-pos enc-err in
      let p2 = out-u32 out-dma p1 still in
      bit-or-u64 (wrapping-shl-u64 (u32-to-u64 in-pos) 32) (u32-to-u64 p2)
    else
      let sid = load-u64-le in-ptr in-pos in
      let len = load-u32-le in-ptr (wrapping-add-u32 in-pos 8) in
      let off = wrapping-add-u32 in-pos 12 in
      let next-in = wrapping-add-u32 off len in
      let bq = wrapping-add-i64 scratch 196608 in
      if eq-u64 sid 0 then
        let er = qpack-process-encoder-stream tbl (wrapping-add-i64 in-ptr (u32-to-i64 off)) 0 len in
        let next-enc-err = if eq-u8 enc-err qpack-ok then er.qe-err else enc-err in
        let next-out = drain-blocked tbl in-ptr bq 0 bcount scratch out-dma out-pos in
        run-dyn-recs tbl in-ptr next-in (wrapping-add-u32 ri 1) rcount scratch bcount out-dma next-out next-enc-err
      else
        let txt = scratch in
        let pairs = wrapping-add-i64 scratch 65536 in
        let dr = qpack-decode-section tbl (wrapping-add-i64 in-ptr (u32-to-i64 off)) len txt 65536 pairs 512 in
        if eq-u8 dr.qd-err qpack-err-blocked then
          let _q = if lt-u32 bcount 512 then bq-store bq bcount sid off len else () in
          run-dyn-recs tbl in-ptr next-in (wrapping-add-u32 ri 1) rcount scratch (wrapping-add-u32 bcount 1) out-dma out-pos enc-err
        else
          let _a = if eq-u8 dr.qd-err qpack-ok && gt-u64 dr.qd-req-insert-count 0 then qpack-table-ack-ric tbl dr.qd-req-insert-count else qpack-ok in
          let p1 = out-u64 out-dma out-pos sid in
          let p2 = out-u8 out-dma p1 dr.qd-err in
          let p3 = out-u8 out-dma p2 1 in
          let p4 = out-u32 out-dma p3 dr.qd-header-count in
          let p5 = if eq-u8 dr.qd-err qpack-ok then emit-pairs pairs txt 0 dr.qd-header-count out-dma p4 else p4 in
          run-dyn-recs tbl in-ptr next-in (wrapping-add-u32 ri 1) rcount scratch bcount out-dma p5 enc-err

  run-files :: I64 -> U32 -> U32 -> U32 -> I64 -> I64 -> U32 ->{IO, MVar} U32
  run-files in-ptr in-pos fi fcount scratch out-dma out-pos =
    if ge-u32 fi fcount then out-pos
    else
      let max-cap = load-u32-le in-ptr in-pos in
      let preset = load-u8-at in-ptr (wrapping-add-u32 in-pos 4) in
      let rcount = load-u32-le in-ptr (wrapping-add-u32 in-pos 5) in
      let recs-start = wrapping-add-u32 in-pos 9 in
      if eq-u32 max-cap 0 then
        let packed = run-zero-hol-recs in-ptr recs-start 0 rcount scratch out-dma out-pos in
        let next-in = wrapping-u64-to-u32 (wrapping-shr-u64 packed 32) in
        let next-out0 = wrapping-u64-to-u32 packed in
        -- Write epilogue (enc_err=0, still_blocked=0) for uniform format
        let p1 = out-u8 out-dma next-out0 qpack-ok in
        let p2 = out-u32 out-dma p1 0 in
        run-files in-ptr next-in (wrapping-add-u32 fi 1) fcount scratch out-dma p2
      else
        case qpack-table-new (u32-to-u64 max-cap) of
          None -> out-pos
          Some tbl ->
            let _pc = if ne-u8 preset 0 then qpack-table-set-capacity tbl (u32-to-u64 max-cap) else qpack-ok in
            let packed = run-dyn-recs tbl in-ptr recs-start 0 rcount scratch 0 out-dma out-pos qpack-ok in
            let next-in = wrapping-u64-to-u32 (wrapping-shr-u64 packed 32) in
            let next-out = wrapping-u64-to-u32 packed in
            let _d = qpack-table-destroy tbl in
            run-files in-ptr next-in (wrapping-add-u32 fi 1) fcount scratch out-dma next-out

  -- Run malformed error vectors (`err_count` records: [sid: u64, len: u32, bytes])
  run-errors :: I64 -> U32 -> U32 -> U32 -> I64 -> I64 -> U32 ->{IO, MVar} U32
  run-errors in-ptr in-pos ei ecount scratch out-dma out-pos =
    if ge-u32 ei ecount then out-pos
    else
      let sid = load-u64-le in-ptr in-pos in
      let len = load-u32-le in-ptr (wrapping-add-u32 in-pos 8) in
      let off = wrapping-add-u32 in-pos 12 in
      let next-in = wrapping-add-u32 off len in
      case qpack-table-new 4096 of
        None -> out-pos
        Some tbl ->
          let _sc = qpack-table-set-capacity tbl 4096 in
          let err = (
            if eq-u64 sid 0 then
              (qpack-process-encoder-stream tbl (wrapping-add-i64 in-ptr (u32-to-i64 off)) 0 len).qe-err
            else
              let txt = scratch in
              let pairs = wrapping-add-i64 scratch 65536 in
              (qpack-decode-section tbl (wrapping-add-i64 in-ptr (u32-to-i64 off)) len txt 65536 pairs 512).qd-err) in
          let _d = qpack-table-destroy tbl in
          let next-out = out-u8 out-dma out-pos err in
          run-errors in-ptr next-in (wrapping-add-u32 ei 1) ecount scratch out-dma next-out

  main :: Unit ->{IO, IO r, MVar} Int
  main _ = with (io = newIO ()) in
    case process-args () of
      Err _ -> 1
      Ok args ->
        case args of
          Cons in-path (Cons out-path _) ->
            case read-file-bytes in-path of
              None -> 2
              Some in-bytes ->
                let scratch-u64 = engine-dma-alloc 262144 4096 in
                let out-u64 = engine-dma-alloc 8388608 4096 in
                if eq-u64 scratch-u64 0 || eq-u64 out-u64 0 then 3
                else
                  let in-ptr = bytes-data in-bytes in
                  let fcount = load-u32-le in-ptr 0 in
                  let err-off = load-u32-le in-ptr 4 in
                  let ecount = load-u32-le in-ptr 8 in
                  let out1 = run-files in-ptr 12 0 fcount (wrapping-u64-to-i64 scratch-u64) (wrapping-u64-to-i64 out-u64) 0 in
                  let out2 = run-errors in-ptr err-off 0 ecount (wrapping-u64-to-i64 scratch-u64) (wrapping-u64-to-i64 out-u64) out1 in
                  let _keep = bytes-len-i64 in-bytes in
                  let ok = write-file-dma out-path (wrapping-u64-to-i64 out-u64) out2 in
                  let _f1 = engine-dma-free scratch-u64 262144 in
                  let _f2 = engine-dma-free out-u64 8388608 in
                  if ok then 0 else 4
          _ -> 5
"#;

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

    let (dir, exe) = build_cinch_bin("qpack-qifs", QPACK_CORPUS_DRIVER);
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

const HTTP1_CORPUS_DRIVER: &str = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Core
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Result
  import Data.String
  import Effect.Process
  import Engine.Types
  import Net.Http.Types
  import Net.Http.V1.Parser
  import Net.Http.V1.Conn
  import Prim.Atomic
  import Prim.Sys

  read-loop :: forall r. using (io :: Io r) => I64 -> Bytes -> I64 -> I64 ->{IO r} Bool
  read-loop fd buf pos total =
    if pos >= total then True
    else
      case sys-read fd buf pos (wrapping-sub-i64 total pos) of
        Err _ -> False
        Ok 0 -> False
        Ok n -> read-loop fd buf (wrapping-add-i64 pos n) total

  read-file-bytes :: forall r. using (io :: Io r) => String ->{IO r} Option Bytes
  read-file-bytes path =
    case sys-open-read path of
      Err _ -> None
      Ok fd ->
        case sys-lseek fd 0 sys-seek-end of
          Err _ -> case sys-close fd of _ -> None
          Ok sz ->
            if sz < 0 then case sys-close fd of _ -> None
            else
              let buf = bytes-new (nat-from-i64 sz) in
              case sys-lseek fd 0 sys-seek-set of
                Err _ -> case sys-close fd of _ -> None
                Ok _ ->
                  let ok = read-loop fd buf 0 sz in
                  case sys-close fd of
                    _ -> if ok then Some buf else None

  write-loop :: forall r. using (io :: Io r) => I64 -> Bytes -> I64 -> I64 ->{IO r} Bool
  write-loop fd buf pos total =
    if pos >= total then True
    else
      case sys-write fd buf pos (wrapping-sub-i64 total pos) of
        Err _ -> False
        Ok 0 -> False
        Ok n -> write-loop fd buf (wrapping-add-i64 pos n) total

  write-file-dma :: forall r. using (io :: Io r) => String -> I64 -> U32 ->{IO r, MVar} Bool
  write-file-dma path src len =
    let n = u32-to-nat len in
    let b = bytes-new n in
    let _ = copy-dma (bytes-data b) src len in
    let _keep = bytes-len-i64 b in
    case sys-create path of
      Err _ -> False
      Ok fd ->
        let ok = write-loop fd b 0 (nat-to-i64 n) in
        case sys-close fd of _ -> ok

  copy-dma :: I64 -> I64 -> U32 ->{MVar} Unit
  copy-dma dst src rem =
    if ge-u32 rem 8 then
      let _ = raw-store-u64 dst (raw-load-u64 src) in
      copy-dma (wrapping-add-i64 dst 8) (wrapping-add-i64 src 8) (wrapping-sub-u32 rem 8)
    else if gt-u32 rem 0 then
      let _ = raw-store-u8 dst (raw-load-u8 src) in
      copy-dma (wrapping-add-i64 dst 1) (wrapping-add-i64 src 1) (wrapping-sub-u32 rem 1)
    else ()

  load-u8-at :: I64 -> U32 ->{MVar} U8
  load-u8-at base off = raw-load-u8 (wrapping-add-i64 base (u32-to-i64 off))

  load-u32-le :: I64 -> U32 ->{MVar} U32
  load-u32-le base off = raw-load-u32 (wrapping-add-i64 base (u32-to-i64 off))

  out-u8 :: I64 -> U32 -> U8 ->{MVar} U32
  out-u8 base pos v =
    let _ = raw-store-u8 (wrapping-add-i64 base (u32-to-i64 pos)) v in
    wrapping-add-u32 pos 1

  out-u16 :: I64 -> U32 -> U16 ->{MVar} U32
  out-u16 base pos v =
    let p1 = out-u8 base pos (wrapping-u16-to-u8 v) in
    out-u8 base p1 (wrapping-u16-to-u8 (wrapping-shr-u16 v 8))

  out-u32 :: I64 -> U32 -> U32 ->{MVar} U32
  out-u32 base pos v =
    let _ = raw-store-u32 (wrapping-add-i64 base (u32-to-i64 pos)) v in
    wrapping-add-u32 pos 4

  out-u64 :: I64 -> U32 -> U64 ->{MVar} U32
  out-u64 base pos v =
    let _ = raw-store-u64 (wrapping-add-i64 base (u32-to-i64 pos)) v in
    wrapping-add-u32 pos 8

  out-bytes :: I64 -> U32 -> I64 -> U32 ->{MVar} U32
  out-bytes base pos src len =
    let _ = copy-dma (wrapping-add-i64 base (u32-to-i64 pos)) src len in
    wrapping-add-u32 pos len

  -- Drain an entire connection stream through `h1-conn-step-dma` (max 256 steps)
  -- accumulating all body chunk bytes into `body-out`. Returns total body bytes written.
  drain-conn :: I64 -> I64 -> U32 -> U32 -> I64 -> I64 -> I64 -> U32 -> U32 ->{MVar} U32
  drain-conn conn rx off len hdrs req-slot body-out bpos steps =
    if eq-u32 steps 0 then bpos
    else
      let ev = h1-conn-step-dma conn rx off len 0 hdrs req-slot in
      if eq-u8 ev.ev-kind h1-ev-error || eq-u8 ev.ev-kind h1-ev-closed || eq-u8 ev.ev-kind h1-ev-need-more then bpos
      else
        let next-bpos = (
          if eq-u8 ev.ev-kind h1-ev-body-chunk && gt-u32 ev.ev-data-len 0 then
            let _ = copy-dma (wrapping-add-i64 body-out (u32-to-i64 bpos)) (wrapping-add-i64 rx (u32-to-i64 ev.ev-data-off)) ev.ev-data-len in
            wrapping-add-u32 bpos ev.ev-data-len
          else bpos) in
        let next-off = wrapping-add-u32 off ev.ev-consumed in
        if ge-u32 next-off len then next-bpos
        else drain-conn conn rx next-off len hdrs req-slot body-out next-bpos (wrapping-sub-u32 steps 1)

  -- Scratch layout (64 KiB):
  --   +0     : hdrs (64 * 20B = 1280B)
  --   +4096  : conn (64B)
  --   +4224  : req-slot (80B)
  --   +8192  : wire-copy (16 KiB)
  --   +24576 : body-accum (16 KiB)
  run-vecs :: I64 -> U32 -> U32 -> U32 -> I64 -> I64 -> U32 ->{MVar} U32
  run-vecs in-ptr in-pos vi vcount scratch out-dma out-pos =
    if ge-u32 vi vcount then out-pos
    else
      let scope = load-u8-at in-ptr in-pos in
      let wlen = load-u32-le in-ptr (wrapping-add-u32 in-pos 1) in
      let woff = wrapping-add-u32 in-pos 5 in
      let next-in = wrapping-add-u32 woff wlen in
      let hdrs = scratch in
      let conn = wrapping-add-i64 scratch 4096 in
      let req-slot = wrapping-add-i64 scratch 4224 in
      let wire = wrapping-add-i64 scratch 8192 in
      let body-buf = wrapping-add-i64 scratch 24576 in
      let _cp = copy-dma wire (wrapping-add-i64 in-ptr (u32-to-i64 woff)) wlen in
      if eq-u8 scope 0 then
        -- request
        let rv = h1-parse-request-dma wire 0 wlen 0 hdrs in
        let p1 = out-u8 out-dma out-pos rv.rv-status in
        let p2 = (
          if eq-u8 rv.rv-status h1-ok then
            let q1 = out-u8 out-dma p1 rv.rv-method in
            let q2 = out-u8 out-dma q1 rv.rv-version in
            let q3 = out-u16 out-dma q2 rv.rv-header-count in
            let q4 = out-u32 out-dma q3 rv.rv-flags in
            let q5 = out-u64 out-dma q4 rv.rv-body-len in
            let q6 = out-u32 out-dma q5 rv.rv-path-len in
            let q7 = out-bytes out-dma q6 (wrapping-add-i64 wire (u32-to-i64 rv.rv-path-off)) rv.rv-path-len in
            let q8 = out-u32 out-dma q7 rv.rv-query-len in
            out-bytes out-dma q8 (wrapping-add-i64 wire (u32-to-i64 rv.rv-query-off)) rv.rv-query-len
          else p1) in
        run-vecs in-ptr next-in (wrapping-add-u32 vi 1) vcount scratch out-dma p2
      else if eq-u8 scope 1 then
        -- chunk_size
        let cs = h1-parse-chunk-size wire 0 wlen in
        let p1 = out-u8 out-dma out-pos cs.cs-status in
        let p2 = out-u64 out-dma p1 cs.cs-size in
        run-vecs in-ptr next-in (wrapping-add-u32 vi 1) vcount scratch out-dma p2
      else if eq-u8 scope 2 then
        -- chunk_crlf
        let st = h1-parse-chunk-crlf wire 0 wlen in
        let p1 = out-u8 out-dma out-pos st in
        run-vecs in-ptr next-in (wrapping-add-u32 vi 1) vcount scratch out-dma p1
      else if eq-u8 scope 3 then
        -- trailers
        let tr = h1-parse-trailers wire 0 wlen 32 in
        let p1 = out-u8 out-dma out-pos tr.tr-status in
        run-vecs in-ptr next-in (wrapping-add-u32 vi 1) vcount scratch out-dma p1
      else
        -- conn_stream
        let _ci = h1-conn-slot-init conn 16 in
        let blen = drain-conn conn wire 0 wlen hdrs req-slot body-buf 0 256 in
        let c = h1-conn-load-dma conn in
        let p1 = out-u8 out-dma out-pos c.conn-state in
        let p2 = out-u8 out-dma p1 c.conn-last-err in
        let p3 = out-u32 out-dma p2 c.conn-requests-parsed in
        let p4 = out-u32 out-dma p3 blen in
        let p5 = out-bytes out-dma p4 body-buf blen in
        run-vecs in-ptr next-in (wrapping-add-u32 vi 1) vcount scratch out-dma p5

  main :: Unit ->{IO, IO r, MVar} Int
  main _ = with (io = newIO ()) in
    case process-args () of
      Err _ -> 1
      Ok args ->
        case args of
          Cons in-path (Cons out-path _) ->
            case read-file-bytes in-path of
              None -> 2
              Some in-bytes ->
                let scratch-u64 = engine-dma-alloc 65536 4096 in
                let out-u64 = engine-dma-alloc 262144 4096 in
                if eq-u64 scratch-u64 0 || eq-u64 out-u64 0 then 3
                else
                  let in-ptr = bytes-data in-bytes in
                  let vcount = load-u32-le in-ptr 0 in
                  let out-len = run-vecs in-ptr 4 0 vcount (wrapping-u64-to-i64 scratch-u64) (wrapping-u64-to-i64 out-u64) 0 in
                  let _keep = bytes-len-i64 in-bytes in
                  let ok = write-file-dma out-path (wrapping-u64-to-i64 out-u64) out-len in
                  let _f1 = engine-dma-free scratch-u64 65536 in
                  let _f2 = engine-dma-free out-u64 262144 in
                  if ok then 0 else 4
          _ -> 5
"#;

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

    let (dir, exe) = build_cinch_bin("http1-garden-cves", HTTP1_CORPUS_DRIVER);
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
