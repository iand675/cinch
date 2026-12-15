//! Text.Flate and Effect.Flate: raw DEFLATE (RFC 1951) compression, decompression,
//! preset dictionaries, and Effect.Stream adapters, cross-checked bidirectionally
//! against Go's official `compress/flate` implementation.
mod common;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const TEXT_FLATE: &str = include_str!("../prelude/text/flate.cinch");
const EFFECT_FLATE: &str = include_str!("../prelude/effect/flate.cinch");
const EFFECT_STREAM: &str = include_str!("../prelude/effect/stream.cinch");

fn flate_project(tag: &str, main_src: &str) -> PathBuf {
    common::project(
        tag,
        &[
            ("text/flate.cinch", TEXT_FLATE),
            ("effect/stream.cinch", EFFECT_STREAM),
            ("effect/flate.cinch", EFFECT_FLATE),
            ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
            ("text/sha256.cinch", include_str!("../prelude/text/sha256.cinch")),
            ("text/binary.cinch", include_str!("../prelude/text/binary.cinch")),
            ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("Main.cinch", main_src),
        ],
    )
}

fn cinch_str(p: &Path) -> String {
    let mut out = String::from("\"");
    for ch in p.to_string_lossy().chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn hex_decode(s: &str) -> Vec<u8> {
    assert!(s.len() % 2 == 0, "odd hex length");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// Varied English prose + JSON corpus (non-trivial entropy, ~24 KiB) to verify real compression ratio.
fn varied_text_corpus() -> Vec<u8> {
    let sentences = [
        "RFC 1951 defines a lossless compressed data format using a combination of the LZ77 algorithm and Huffman coding.",
        "Each block begins with a three-bit header specifying whether it is the final block and which encoding type follows.",
        "Stored blocks align to the next byte boundary and carry a sixteen-bit length paired with its one's complement.",
        "Fixed Huffman blocks use predefined bit lengths for literals, match lengths, and five-bit distance codes.",
        "Dynamic Huffman blocks transmit compact run-length encoded code lengths using a secondary nineteen-symbol alphabet.",
        "A sliding window of thirty-two kilobytes permits back-references across recent output or a preset dictionary.",
        "Package-merge computes optimal length-limited canonical prefix codes bounded at fifteen or seven bits.",
        "Sync flushes emit an empty stored block so streaming readers can immediately decode every byte written so far.",
    ];
    let mut out = String::new();
    let mut state: u32 = 0x2468ace1;
    for i in 0..220 {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let idx = ((state >> 24) as usize) % sentences.len();
        out.push_str(&format!(
            "{{\"seq\":{},\"code\":{},\"text\":\"{}\"}}\n",
            i,
            state % 997,
            sentences[idx]
        ));
    }
    out.into_bytes()
}

fn prng_bytes(n: usize, seed: u32) -> Vec<u8> {
    let mut out = vec![0u8; n];
    let mut s = seed;
    for b in &mut out {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        *b = (s >> 24) as u8;
    }
    out
}

fn repetitive_pattern(n: usize) -> Vec<u8> {
    let pat = b"alpha-beta-gamma-delta-epsilon-zeta-0123456789\n";
    (0..n).map(|i| pat[i % pat.len()]).collect()
}

fn geometric_bytes(n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n];
    let mut s: u32 = 0x13579bdf;
    for b in &mut out {
        s = s.wrapping_mul(1103515245).wrapping_add(12345);
        *b = s.trailing_zeros().min(20) as u8;
    }
    out
}

/// Every declaration in Text.Flate and Effect.Flate carries canonical documentation.
#[test]
fn flate_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Flate", TEXT_FLATE);
    common::assert_documented("Effect.Flate", EFFECT_FLATE);
}

/// Text.Flate decodes all 73 Go 1.24 compress/flate reference streams bit-for-bit
/// (levels 0, 1, 6, 9, -2, preset dictionaries including 40 KiB, >64 KiB multi-block,
/// geometric Huffman trees, sync-flushed streams, and trailing-byte streams).
#[test]
fn flate_decodes_all_go_reference_streams() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/flate-vectors.json")).unwrap();
    let streams = fixture["streams"].as_array().unwrap();
    assert!(streams.len() >= 70, "expected >= 70 Go vectors, got {}", streams.len());

    let scratch = tempfile::tempdir().unwrap();
    let mut checks = Vec::new();
    for (i, row) in streams.iter().enumerate() {
        let packed = hex_decode(row["packed_hex"].as_str().unwrap());
        let dict = hex_decode(row["dict_hex"].as_str().unwrap());
        let size = row["size"].as_u64().unwrap();
        let trailing = row["trailing"].as_u64().unwrap();
        let sha = row["plain_sha256"].as_str().unwrap();
        let plain_hex = row["plain_hex"].as_str().unwrap();

        let packed_path = scratch.path().join(format!("packed_{i}.bin"));
        let dict_path = scratch.path().join(format!("dict_{i}.bin"));
        std::fs::write(&packed_path, &packed).unwrap();
        std::fs::write(&dict_path, &dict).unwrap();

        let expected_consumed = packed.len() as u64 - trailing;
        if !plain_hex.is_empty() {
            let plain = hex_decode(plain_hex);
            let plain_path = scratch.path().join(format!("plain_{i}.bin"));
            std::fs::write(&plain_path, &plain).unwrap();
            checks.push(format!(
                "check-exact {} {} {} {}",
                cinch_str(&packed_path),
                cinch_str(&dict_path),
                cinch_str(&plain_path),
                expected_consumed
            ));
        } else {
            checks.push(format!(
                "check-sha {} {} {} {:?} {}",
                cinch_str(&packed_path),
                cinch_str(&dict_path),
                size,
                sha,
                expected_consumed
            ));
        }
    }

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_flate", "flate_decodes_all_go_reference_streams"), &[("_p0", &(checks
            .iter()
            .map(|c| format!("(\\x -> {c})"))
            .collect::<Vec<_>>()
            .join(",\n      ")).to_string())]);

    let dir = flate_project("flate_decode_go", &main_src);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    if code != 200 {
        let name = streams
            .get(code as usize)
            .and_then(|v| v["name"].as_str())
            .unwrap_or("<unknown>");
        panic!(
            "Go vector #{code} ({name}) failed to decode accurately in Text.Flate (exit {code})"
        );
    }
}

/// Text.Flate rejects malformed streams, invalid levels, and output-limit violations with named errors.
#[test]
fn flate_rejects_malformed_streams_and_limits() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/flate-vectors.json")).unwrap();
    let errors = fixture["errors"].as_array().unwrap();

    let mut rows: Vec<String> = errors
        .iter()
        .map(|row| {
            format!(
                "check-malformed {:?} {:?}",
                row["packed_hex"].as_str().unwrap(),
                row["expected"].as_str().unwrap()
            )
        })
        .collect();
    rows.push("check-bad-levels ()".to_string());
    rows.push("check-output-limit ()".to_string());
    rows.push("check-messages ()".to_string());

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_flate", "flate_rejects_malformed_streams_and_limits"), &[("_p0", &(rows.join(",\n    ")).to_string())]);

    let dir = flate_project("flate_errors", &main_src);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "malformed/error check #{code} failed");
}

/// Text.Flate compresses across levels 0/1/3/6/9/HuffmanOnly and preset dictionaries,
/// achieves real compression ratios (>3x on varied text, >50x on repeated patterns),
/// roundtrips under Text.Flate, AND every emitted stream decodes bit-for-bit under Go `compress/flate`.
#[test]
fn flate_encoder_compresses_and_interops_with_go() {
    let scratch = tempfile::tempdir().unwrap();

    let text_24k = varied_text_corpus();
    let rep_80k = repetitive_pattern(80000);
    let run_80k = vec![b'Z'; 80000];
    let prng_4k = prng_bytes(4096, 42);
    let prng_70k = prng_bytes(70000, 999);
    let geom_8k = geometric_bytes(8192);
    let short_dict = b"{\"seq\":1,\"code\":123,\"text\":\"RFC 1951 defines a lossless compressed data format using a combination of the LZ77 algorithm and Huffman coding.\"}\n".to_vec();
    let dict_target = b"{\"seq\":1,\"code\":123,\"text\":\"RFC 1951 defines a lossless compressed data format using a combination of the LZ77 algorithm and Huffman coding.\"}\n{\"seq\":2,\"code\":123,\"text\":\"RFC 1951 defines a lossless compressed data format\"}".to_vec();
    let mut dict_40k = vec![b'a'; 40000];
    for (i, b) in dict_40k.iter_mut().enumerate() {
        *b = b'a' + (i % 26) as u8;
    }
    dict_40k[40000 - 32768..40000 - 32768 + 38].copy_from_slice(b"WINDOW-START-32768-BOUNDARY-SENTINEL!!");
    dict_40k[40000 - 40..].copy_from_slice(b"WINDOW-END-40000-TAIL-SENTINEL-PAYLOAD!!");
    let dict_40k_target = b"lead WINDOW-START-32768-BOUNDARY-SENTINEL!! gap WINDOW-END-40000-TAIL-SENTINEL-PAYLOAD!! end".to_vec();

    let inputs: Vec<(&str, Vec<u8>, Vec<u8>)> = vec![
        ("empty", vec![], vec![]),
        ("one", b"A".to_vec(), vec![]),
        ("hello", b"Hello, RFC 1951 DEFLATE world!".to_vec(), vec![]),
        ("text_24k", text_24k.clone(), vec![]),
        ("rep_80k", rep_80k.clone(), vec![]),
        ("run_80k", run_80k.clone(), vec![]),
        ("geom_8k", geom_8k.clone(), vec![]),
        ("prng_4k", prng_4k.clone(), vec![]),
        ("prng_70k", prng_70k.clone(), vec![]),
        ("dict_short", dict_target.clone(), short_dict.clone()),
        ("dict_40k", dict_40k_target.clone(), dict_40k.clone()),
        ("dict_short_nodict", dict_target.clone(), vec![]),
    ];

    let levels: Vec<(&str, &str)> = vec![
        ("l0", "FlateNoCompression"),
        ("l1", "FlateBestSpeed"),
        ("l3", "(FlateLevel 3)"),
        ("l6", "FlateDefaultCompression"),
        ("l9", "FlateBestCompression"),
        ("huff", "FlateHuffmanOnly"),
    ];

    struct Job {
        name: String,
        plain_path: PathBuf,
        dict_path: PathBuf,
        out_path: PathBuf,
        plain_len: usize,
        has_dict: bool,
    }

    let mut jobs = Vec::new();
    let mut checks = Vec::new();

    for (in_name, plain, dict) in &inputs {
        let plain_path = scratch.path().join(format!("in_{in_name}.bin"));
        let dict_path = scratch.path().join(format!("dict_{in_name}.bin"));
        std::fs::write(&plain_path, plain).unwrap();
        std::fs::write(&dict_path, dict).unwrap();

        let lv_list: Vec<(&str, &str)> = if *in_name == "dict_short_nodict" {
            vec![("l6", "FlateDefaultCompression")]
        } else if *in_name == "prng_70k" {
            vec![("l0", "FlateNoCompression"), ("l1", "FlateBestSpeed"), ("l6", "FlateDefaultCompression")]
        } else {
            levels.clone()
        };

        for (lv_name, lv_expr) in lv_list {
            let job_name = format!("{in_name}_{lv_name}");
            let out_path = scratch.path().join(format!("out_{job_name}.flate"));
            checks.push(format!(
                "compress-and-verify {lv_expr} {} {} {}",
                cinch_str(&plain_path),
                cinch_str(&dict_path),
                cinch_str(&out_path)
            ));
            jobs.push(Job {
                name: job_name,
                plain_path: plain_path.clone(),
                dict_path: dict_path.clone(),
                out_path,
                plain_len: plain.len(),
                has_dict: !dict.is_empty(),
            });
        }
    }

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_flate", "flate_encoder_compresses_and_interops_with_go"), &[("_p0", &(checks
            .iter()
            .map(|c| format!("(\\x -> {c})"))
            .collect::<Vec<_>>()
            .join(",\n      ")).to_string())]);

    let dir = flate_project("flate_encode", &main_src);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(
        code, 200,
        "Cinch encode/self-roundtrip failed on job #{code} ({})",
        jobs.get(code as usize).map(|j| j.name.as_str()).unwrap_or("?")
    );

    // Verify REAL compression ratios and dynamic Huffman emission!
    let size_of = |name: &str| -> usize {
        let j = jobs.iter().find(|j| j.name == name).unwrap();
        std::fs::metadata(&j.out_path).unwrap().len() as usize
    };
    let bytes_of = |name: &str| -> Vec<u8> {
        let j = jobs.iter().find(|j| j.name == name).unwrap();
        std::fs::read(&j.out_path).unwrap()
    };

    let text_l6 = size_of("text_24k_l6");
    let text_l9 = size_of("text_24k_l9");
    let text_ratio = text_24k.len() as f64 / text_l6 as f64;
    assert!(
        text_ratio > 3.0,
        "expected >3x compression on varied text_24k at default level, got {:.2}x ({} -> {} bytes)",
        text_ratio,
        text_24k.len(),
        text_l6
    );
    assert!(
        text_l9 <= text_l6 + 64,
        "expected level 9 ({text_l9}) to be competitive with level 6 ({text_l6})"
    );
    // Verify dynamic Huffman block type (BTYPE = 2) is emitted on text_24k and geom_8k!
    assert_eq!((bytes_of("text_24k_l6")[0] >> 1) & 3, 2, "expected dynamic Huffman block on text_24k_l6");
    assert_eq!((bytes_of("geom_8k_huff")[0] >> 1) & 3, 2, "expected dynamic Huffman block on geom_8k_huff");

    let rep_l6 = size_of("rep_80k_l6");
    let rep_ratio = rep_80k.len() as f64 / rep_l6 as f64;
    assert!(
        rep_ratio > 50.0,
        "expected >50x compression on repeated pattern rep_80k, got {:.2}x ({} -> {} bytes)",
        rep_ratio,
        rep_80k.len(),
        rep_l6
    );

    let run_l6 = size_of("run_80k_l6");
    let run_ratio = run_80k.len() as f64 / run_l6 as f64;
    assert!(
        run_ratio > 200.0,
        "expected >200x compression on 80 KiB single-byte run, got {:.2}x ({} -> {} bytes)",
        run_ratio,
        run_80k.len(),
        run_l6
    );

    // Preset dictionary must strictly improve compression on dict_short!
    let with_dict = size_of("dict_short_l6");
    let without_dict = size_of("dict_short_nodict_l6");
    assert!(
        with_dict < without_dict,
        "expected preset dictionary to shrink compressed output: with_dict={with_dict} vs without_dict={without_dict}"
    );

    // Incompressible PRNG bytes must fall back to stored blocks (no significant expansion)!
    let prng_70k_l6 = size_of("prng_70k_l6");
    assert!(
        prng_70k_l6 <= prng_70k.len() + 20,
        "expected stored-block fallback on incompressible prng_70k, got {prng_70k_l6} bytes for {} input",
        prng_70k.len()
    );

    // Cross-check EVERY SINGLE Cinch-compressed stream with REAL Go 1.24 `compress/flate`!
    let verifier_path = scratch.path().join("verify_go.go");
    let manifest_path = scratch.path().join("manifest.json");
    let manifest: Vec<Value> = jobs
        .iter()
        .map(|j| {
            serde_json::json!({
                "name": j.name,
                "plain": j.plain_path.to_string_lossy(),
                "dict": if j.has_dict { j.dict_path.to_string_lossy().to_string() } else { String::new() },
                "packed": j.out_path.to_string_lossy(),
                "plain_len": j.plain_len,
            })
        })
        .collect();
    std::fs::write(&manifest_path, serde_json::to_string(&manifest).unwrap()).unwrap();
    std::fs::write(
        &verifier_path,
        r#"package main
import (
	"bytes"
	"compress/flate"
	"encoding/json"
	"fmt"
	"io"
	"os"
)
type Job struct {
	Name   string `json:"name"`
	Plain  string `json:"plain"`
	Dict   string `json:"dict"`
	Packed string `json:"packed"`
}
func main() {
	raw, err := os.ReadFile(os.Args[1])
	if err != nil { panic(err) }
	var jobs []Job
	if err := json.Unmarshal(raw, &jobs); err != nil { panic(err) }
	for _, j := range jobs {
		packed, err := os.ReadFile(j.Packed)
		if err != nil { panic(err) }
		want, err := os.ReadFile(j.Plain)
		if err != nil { panic(err) }
		var r io.ReadCloser
		if j.Dict != "" {
			dict, err := os.ReadFile(j.Dict)
			if err != nil { panic(err) }
			r = flate.NewReaderDict(bytes.NewReader(packed), dict)
		} else {
			r = flate.NewReader(bytes.NewReader(packed))
		}
		got, err := io.ReadAll(r)
		_ = r.Close()
		if err != nil {
			fmt.Fprintf(os.Stderr, "FAIL %s: Go flate.Reader error: %v\n", j.Name, err)
			os.Exit(1)
		}
		if !bytes.Equal(got, want) {
			fmt.Fprintf(os.Stderr, "FAIL %s: Go decoded %d bytes != expected %d bytes\n", j.Name, len(got), len(want))
			os.Exit(1)
		}
	}
	// Negative control: flipping a byte in a non-empty compressed stream must fail or mismatch in Go.
	for _, j := range jobs {
		if j.Name == "text_24k_l6" {
			packed, _ := os.ReadFile(j.Packed)
			want, _ := os.ReadFile(j.Plain)
			corrupt := append([]byte(nil), packed...)
			corrupt[len(corrupt)/2] ^= 0xFF
			r := flate.NewReader(bytes.NewReader(corrupt))
			got, err := io.ReadAll(r)
			_ = r.Close()
			if err == nil && bytes.Equal(got, want) {
				fmt.Fprintf(os.Stderr, "CONTROL FAIL: corrupted text_24k_l6 unexpectedly decoded identically in Go\n")
				os.Exit(1)
			}
		}
	}
	fmt.Printf("Go compress/flate verified %d Cinch-compressed streams bit-for-bit (+ negative control)!\n", len(jobs))
}
"#,
    )
    .unwrap();

    let go_out = Command::new("go")
        .env("GOCACHE", "/tmp/go-cache")
        .env("GOTELEMETRY", "off")
        .arg("run")
        .arg(&verifier_path)
        .arg(&manifest_path)
        .output()
        .expect("spawn go verifier");
    assert!(
        go_out.status.success(),
        "Go compress/flate verification failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&go_out.stdout),
        String::from_utf8_lossy(&go_out.stderr)
    );
    eprintln!(
        "{} (text_24k: {:.2}x, rep_80k: {:.2}x, run_80k: {:.2}x, dict: {} vs {} bytes)",
        String::from_utf8_lossy(&go_out.stdout).trim(),
        text_ratio,
        rep_ratio,
        run_ratio,
        with_dict,
        without_dict
    );
}

/// Effect.Flate streaming writer (with sync-flush, multi-block, preset dict, reset, finish)
/// and streaming reader (incremental small reads, fragmented 7-byte source, trailing bytes,
/// dict, output limit, corrupt/truncated error propagation) roundtrip and interop with Go.
#[test]
fn effect_flate_streaming_roundtrip_and_go_interop() {
    let scratch = tempfile::tempdir().unwrap();
    let stream_out_path = scratch.path().join("streamed_sync.flate");
    let big_input = repetitive_pattern(75000);
    let big_path = scratch.path().join("big_stream_in.bin");
    let big_out_path = scratch.path().join("big_stream.flate");
    std::fs::write(&big_path, &big_input).unwrap();

    let main_src = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_flate", "effect_flate_streaming_roundtrip_and_go_interop"), &[("sync_out", &(cinch_str(&stream_out_path)).to_string()), ("big_in", &(cinch_str(&big_path)).to_string()), ("big_out", &(cinch_str(&big_out_path)).to_string())]);

    let dir = flate_project("flate_effect_stream", &main_src);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "Effect.Flate streaming test #{code} failed");

    // Cross-check BOTH streamed outputs with Go compress/flate!
    let verifier_path = scratch.path().join("verify_stream.go");
    std::fs::write(
        &verifier_path,
        r#"package main
import (
	"bytes"
	"compress/flate"
	"fmt"
	"io"
	"os"
)
func verify(packedPath string, want []byte) {
	packed, err := os.ReadFile(packedPath)
	if err != nil { panic(err) }
	r := flate.NewReader(bytes.NewReader(packed))
	got, err := io.ReadAll(r)
	_ = r.Close()
	if err != nil {
		fmt.Fprintf(os.Stderr, "Go failed on %s: %v\n", packedPath, err)
		os.Exit(1)
	}
	if !bytes.Equal(got, want) {
		fmt.Fprintf(os.Stderr, "Go mismatch on %s: got %d want %d\n", packedPath, len(got), len(want))
		os.Exit(1)
	}
}
func main() {
	wantSync := []byte("First streaming chunk with repeated words words words!\nSecond streaming chunk referencing repeated words after sync flush!\nThird final chunk completing the raw DEFLATE stream.")
	verify(os.Args[1], wantSync)
	wantBig, err := os.ReadFile(os.Args[2])
	if err != nil { panic(err) }
	verify(os.Args[3], wantBig)
}
"#,
    )
    .unwrap();

    let go_out = Command::new("go")
        .env("GOCACHE", "/tmp/go-cache")
        .env("GOTELEMETRY", "off")
        .arg("run")
        .arg(&verifier_path)
        .arg(&stream_out_path)
        .arg(&big_path)
        .arg(&big_out_path)
        .output()
        .expect("spawn go stream verifier");
    assert!(
        go_out.status.success(),
        "Go verification of Effect.Flate streams failed:\n{}",
        String::from_utf8_lossy(&go_out.stderr)
    );
}
