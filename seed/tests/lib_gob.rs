//! Comprehensive tests for `Text.Gob` and `Effect.Gob` against Go 1.24's `encoding/gob`:
//! 1. Decodes all 76 Go-generated wire vectors (`seed/tests/fixtures/gob-vectors.json`) covering
//!    primitives, byte-reversed floats (including -0.0, +/-Inf, NaN, subnormal), strings, bytes,
//!    complex128, slices, fixed arrays, maps, structs with omitted zero fields and nested structs,
//!    and multi-value streams reusing transmitted type descriptors; plus full re-encode roundtrips.
//! 2. Bidirectional wire interop: Cinch encodes values and multi-message streams using `Text.Gob`
//!    and `Effect.Gob`, and Go's real `encoding/gob.NewDecoder` decodes and verifies every byte.
//! 3. Streaming `Effect.Gob` over `Effect.Stream` with type-ID reuse verification, 1-byte chunked
//!    readers, short-write writers, clean EOF vs truncation, and struct field helpers.
//! 4. Rejects all 18 malformed, truncated, overflow, unknown-type, duplicate-type, cyclic, and
//!    corrupt wire streams in both `Text.Gob` and `Effect.Gob`.
//! 5. Verifies canonical module-owned documentation on `Text.Gob` and `Effect.Gob`.
mod common;

use serde_json::Value;
use std::process::Command;

/// Shared prelude files required by `Text.Gob`, `Effect.Gob`, and the test helpers.
fn gob_project(tag: &str, main: &str) -> std::path::PathBuf {
    common::project(
        tag,
        &[
            ("data/float.cinch", include_str!("../prelude/data/float.cinch")),
            ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("effect/stream.cinch", include_str!("../prelude/effect/stream.cinch")),
            ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
            ("text/gob.cinch", include_str!("../prelude/text/gob.cinch")),
            ("effect/gob.cinch", include_str!("../prelude/effect/gob.cinch")),
            ("Main.cinch", main),
        ],
    )
}

/// Format a Rust string as a Cinch string literal.
fn lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Format a signed 64-bit integer string as a Cinch `I64` expression (handles MinInt64 safely).
fn i64_expr(s: &str) -> String {
    if s == "-9223372036854775808" {
        "min-bound-i64".to_string()
    } else if let Some(rest) = s.strip_prefix('-') {
        format!("(wrapping-neg-i64 {rest})")
    } else {
        s.to_string()
    }
}

/// Format an unsigned 64-bit integer string as a Cinch `U64` expression.
fn u64_expr(s: &str) -> String {
    s.to_string()
}

/// Format a 16-hex-digit IEEE-754 bit pattern as a Cinch `F64` expression.
fn f64_bits_expr(hex16: &str) -> String {
    format!("(f64-from-bits 0x{hex16})")
}

/// Build the Cinch check expression for one Go reference vector.
fn vector_check_expr(v: &Value) -> String {
    let cat = v["category"].as_str().unwrap();
    let hex_wire = lit(v["hex"].as_str().unwrap());
    let exp = &v["expected"];
    match cat {
        "bool" => {
            let b = if exp.as_bool().unwrap() { "True" } else { "False" };
            format!("check-one {hex_wire} (GobBool {b})")
        }
        "int" => {
            let i = i64_expr(exp.as_str().unwrap());
            format!("check-one {hex_wire} (GobInt {i})")
        }
        "uint" => {
            let u = u64_expr(exp.as_str().unwrap());
            format!("check-one {hex_wire} (GobUint {u})")
        }
        "float" => {
            let f = f64_bits_expr(exp.as_str().unwrap());
            format!("check-one {hex_wire} (GobFloat {f})")
        }
        "string" => {
            let s = lit(exp.as_str().unwrap());
            format!("check-one {hex_wire} (GobString {s})")
        }
        "bytes" => {
            let bhex = lit(exp.as_str().unwrap());
            format!("check-one {hex_wire} (GobBytes (must-hex {bhex}))")
        }
        "complex" => {
            let arr = exp.as_array().unwrap();
            let re = f64_bits_expr(arr[0].as_str().unwrap());
            let im = f64_bits_expr(arr[1].as_str().unwrap());
            format!("check-one {hex_wire} (GobComplex {re} {im})")
        }
        "slice_int" => {
            let elems: Vec<String> = exp
                .as_array()
                .unwrap()
                .iter()
                .map(|x| format!("GobInt {}", i64_expr(x.as_str().unwrap())))
                .collect();
            format!("check-one {hex_wire} (gob-slice [{}])", elems.join(", "))
        }
        "slice_str" => {
            let elems: Vec<String> = exp
                .as_array()
                .unwrap()
                .iter()
                .map(|x| format!("GobString {}", lit(x.as_str().unwrap())))
                .collect();
            format!("check-one {hex_wire} (gob-slice [{}])", elems.join(", "))
        }
        "slice_nested" => {
            let outer: Vec<String> = exp
                .as_array()
                .unwrap()
                .iter()
                .map(|row| {
                    let inner: Vec<String> = row
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| format!("GobInt {}", i64_expr(x.as_str().unwrap())))
                        .collect();
                    format!("gob-slice [{}]", inner.join(", "))
                })
                .collect();
            format!("check-one {hex_wire} (gob-slice [{}])", outer.join(", "))
        }
        "array_int" => {
            let elems: Vec<String> = exp
                .as_array()
                .unwrap()
                .iter()
                .map(|x| format!("GobInt {}", i64_expr(x.as_str().unwrap())))
                .collect();
            format!("check-one {hex_wire} (gob-array [{}])", elems.join(", "))
        }
        "array_uint" => {
            let elems: Vec<String> = exp
                .as_array()
                .unwrap()
                .iter()
                .map(|x| format!("GobUint {}", u64_expr(x.as_str().unwrap())))
                .collect();
            format!("check-one {hex_wire} (gob-array [{}])", elems.join(", "))
        }
        "map_str_int" => {
            let mut pairs: Vec<String> = exp
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| format!("(GobString {}, GobInt {})", lit(k), i64_expr(v.as_str().unwrap())))
                .collect();
            pairs.sort();
            format!("check-map {hex_wire} [{}]", pairs.join(", "))
        }
        "map_int_str" => {
            let mut pairs: Vec<String> = exp
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| format!("(GobInt {}, GobString {})", i64_expr(k), lit(v.as_str().unwrap())))
                .collect();
            pairs.sort();
            format!("check-map {hex_wire} [{}]", pairs.join(", "))
        }
        "struct_empty" => format!("check-one {hex_wire} (gob-struct \"Empty\" [])"),
        "struct_point" => {
            let x = i64_expr(exp["X"].as_str().unwrap());
            let y = i64_expr(exp["Y"].as_str().unwrap());
            format!("check-one {hex_wire} (gob-struct \"Point\" [(\"X\", GobInt {x}), (\"Y\", GobInt {y})])")
        }
        "struct_outer" => {
            let title = lit(exp["Title"].as_str().unwrap());
            let ic = i64_expr(exp["Inner"]["Code"].as_str().unwrap());
            let il = lit(exp["Inner"]["Label"].as_str().unwrap());
            let cnt = i64_expr(exp["Count"].as_str().unwrap());
            let ec = i64_expr(exp["Extra"]["Code"].as_str().unwrap());
            let el = lit(exp["Extra"]["Label"].as_str().unwrap());
            format!(
                "check-one {hex_wire} (gob-struct \"Outer\" [(\"Title\", GobString {title}), (\"Inner\", gob-struct \"Inner\" [(\"Code\", GobInt {ic}), (\"Label\", GobString {il})]), (\"Count\", GobInt {cnt}), (\"Extra\", gob-struct \"Inner\" [(\"Code\", GobInt {ec}), (\"Label\", GobString {el})])])"
            )
        }
        "struct_person" => {
            let name = lit(exp["Name"].as_str().unwrap());
            let age = i64_expr(exp["Age"].as_str().unwrap());
            let active = if exp["Active"].as_bool().unwrap() { "True" } else { "False" };
            let score = f64_bits_expr(exp["Score"].as_str().unwrap());
            let tag = lit(exp["Tag"].as_str().unwrap());
            let scores: Vec<String> = exp["Scores"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| format!("GobInt {}", i64_expr(x.as_str().unwrap())))
                .collect();
            let meta: Vec<String> = exp["Meta"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| format!("(GobString {}, GobString {})", lit(k), lit(v.as_str().unwrap())))
                .collect();
            format!(
                "check-one {hex_wire} (gob-struct \"Person\" [(\"Name\", GobString {name}), (\"Age\", GobInt {age}), (\"Active\", GobBool {active}), (\"Score\", GobFloat {score}), (\"Tag\", GobBytes (must-hex {tag})), (\"Scores\", gob-slice [{}]), (\"Meta\", gob-map [{}])])",
                scores.join(", "),
                meta.join(", ")
            )
        }
        "struct_with_array" => {
            let id = i64_expr(exp["Id"].as_str().unwrap());
            let fixed: Vec<String> = exp["Fixed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| format!("GobInt {}", i64_expr(x.as_str().unwrap())))
                .collect();
            let note = lit(exp["Note"].as_str().unwrap());
            format!(
                "check-one {hex_wire} (gob-struct \"WithArray\" [(\"Id\", GobInt {id}), (\"Fixed\", gob-array [{}]), (\"Note\", GobString {note})])",
                fixed.join(", ")
            )
        }
        "slice_points" => {
            let pts: Vec<String> = exp
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let x = i64_expr(p["X"].as_str().unwrap());
                    let y = i64_expr(p["Y"].as_str().unwrap());
                    format!("gob-struct \"Point\" [(\"X\", GobInt {x}), (\"Y\", GobInt {y})]")
                })
                .collect();
            format!("check-one {hex_wire} (gob-slice [{}])", pts.join(", "))
        }
        "struct_with_complex" => {
            let c = exp["C"].as_array().unwrap();
            let zc = exp["ZeroC"].as_array().unwrap();
            let u = u64_expr(exp["U"].as_str().unwrap());
            format!(
                "check-one {hex_wire} (gob-struct \"WithComplex\" [(\"C\", GobComplex {} {}), (\"ZeroC\", GobComplex {} {}), (\"U\", GobUint {u})])",
                f64_bits_expr(c[0].as_str().unwrap()),
                f64_bits_expr(c[1].as_str().unwrap()),
                f64_bits_expr(zc[0].as_str().unwrap()),
                f64_bits_expr(zc[1].as_str().unwrap()),
            )
        }
        "stream_points" => {
            let pts: Vec<String> = exp
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let x = i64_expr(p["X"].as_str().unwrap());
                    let y = i64_expr(p["Y"].as_str().unwrap());
                    format!("gob-struct \"Point\" [(\"X\", GobInt {x}), (\"Y\", GobInt {y})]")
                })
                .collect();
            format!("check-stream {hex_wire} [{}]", pts.join(", "))
        }
        "stream_mixed" => {
            format!(
                "check-stream {hex_wire} [GobInt (wrapping-neg-i64 42), GobString \"hello\", gob-struct \"Point\" [(\"X\", GobInt 3), (\"Y\", GobInt 4)], GobBool True, gob-struct \"Point\" [(\"X\", GobInt 5), (\"Y\", GobInt 6)], gob-slice [GobInt 7, GobInt 8], gob-slice [GobInt 9]]"
            )
        }
        other => panic!("unhandled vector category: {other}"),
    }
}

/// 1. Every Go 1.24 `encoding/gob` reference vector decodes accurately and round-trips cleanly.
#[test]
fn gob_decodes_all_go_reference_vectors() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/gob-vectors.json")).unwrap();
    let vectors = fixture["vectors"].as_array().unwrap();
    assert_eq!(vectors.len(), 76, "expected 76 Go gob reference vectors");

    let checks: Vec<String> = vectors.iter().map(vector_check_expr).collect();
    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_gob", "gob_decodes_all_go_reference_vectors"), &[("_p0", &(checks.join(",\n    ")).to_string())]);

    let dir = gob_project("gob_vectors", &main);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "first failing Go reference vector (1-based index): {code}");
}

/// 2. Bidirectional wire interop: Go's real `encoding/gob.NewDecoder` decodes Cinch-encoded streams.
#[test]
fn gob_cinch_encoded_streams_decode_in_go() {
    let main = common::cinch_corpus::source("lib_gob", "gob_cinch_encoded_streams_decode_in_go");

    let dir = gob_project("gob_interop", main);
    let orig_cwd = std::env::current_dir().unwrap();
    // Run Cinch binary inside dir so cinch_gob_out.txt lands in dir.
    let exe = common::build(&dir, "Main.cinch", "gob_interop_bin").expect("build interop binary");
    let status = Command::new(&exe).current_dir(&dir).status().expect("run interop binary");
    assert_eq!(status.code(), Some(200), "Cinch interop encoder exited with {:?}", status.code());

    // Write a real Go 1.24 verifier using encoding/gob.NewDecoder to decode EVERY Cinch-encoded stream!
    let go_verifier = r#"package main

import (
	"bytes"
	"encoding/gob"
	"encoding/hex"
	"fmt"
	"io"
	"math"
	"os"
	"reflect"
	"strings"
)

type Point struct {
	X int64
	Y int64
}

type Inner struct {
	Code  int64
	Label string
}

type Outer struct {
	Title string
	Inner Inner
	Count int64
	Extra Inner
}

type Person struct {
	Name   string
	Age    int64
	Active bool
	Score  float64
	Tag    []byte
	Scores []int64
	Meta   map[string]string
}

type WithArray struct {
	Id    int64
	Fixed [3]int64
	Note  string
}

func mustDecode[T any](raw []byte) T {
	var out T
	dec := gob.NewDecoder(bytes.NewReader(raw))
	if err := dec.Decode(&out); err != nil {
		panic(fmt.Sprintf("gob.Decode failed: %v", err))
	}
	var extra any
	if err := dec.Decode(&extra); err != io.EOF {
		panic(fmt.Sprintf("expected EOF after single decode, got %v", err))
	}
	return out
}

func main() {
	data, err := os.ReadFile("cinch_gob_out.txt")
	if err != nil {
		panic(err)
	}
	cases := map[string][]byte{}
	for _, line := range strings.Split(strings.TrimSpace(string(data)), "\n") {
		parts := strings.SplitN(line, "=", 2)
		if len(parts) != 2 || strings.HasPrefix(parts[1], "ERR:") {
			panic("bad line: " + line)
		}
		raw, err := hex.DecodeString(parts[1])
		if err != nil {
			panic(err)
		}
		cases[parts[0]] = raw
	}

	if v := mustDecode[bool](cases["bool_true"]); !v {
		panic("bool_true mismatch")
	}
	if v := mustDecode[int64](cases["int_min64"]); v != math.MinInt64 {
		panic(fmt.Sprintf("int_min64 got %d", v))
	}
	if v := mustDecode[int64](cases["int_neg129"]); v != -129 {
		panic(fmt.Sprintf("int_neg129 got %d", v))
	}
	if v := mustDecode[uint64](cases["uint_max64"]); v != math.MaxUint64 {
		panic(fmt.Sprintf("uint_max64 got %d", v))
	}
	if v := mustDecode[float64](cases["float_17"]); v != 17.0 {
		panic(fmt.Sprintf("float_17 got %v", v))
	}
	if v := mustDecode[float64](cases["float_neg0"]); math.Float64bits(v) != 0x8000000000000000 {
		panic(fmt.Sprintf("float_neg0 bits %016x", math.Float64bits(v)))
	}
	if v := mustDecode[float64](cases["float_nan"]); !math.IsNaN(v) {
		panic(fmt.Sprintf("float_nan got %v", v))
	}
	if v := mustDecode[string](cases["string_utf8"]); v != "Cinch→Go🚀" {
		panic(fmt.Sprintf("string_utf8 got %q", v))
	}
	if v := mustDecode[[]byte](cases["bytes_raw"]); !bytes.Equal(v, []byte{0xde, 0xad, 0xbe, 0xef}) {
		panic(fmt.Sprintf("bytes_raw got %x", v))
	}
	if v := mustDecode[complex128](cases["complex_val"]); v != complex(-1.5, 4.5) {
		panic(fmt.Sprintf("complex_val got %v", v))
	}
	if v := mustDecode[[]int64](cases["slice_int"]); !reflect.DeepEqual(v, []int64{0, 1, -1, 1024}) {
		panic(fmt.Sprintf("slice_int got %v", v))
	}
	if v := mustDecode[[4]int64](cases["array_int4"]); v != [4]int64{5, 0, -7, 9} {
		panic(fmt.Sprintf("array_int4 got %v", v))
	}
	wantMap := map[string]int64{"k1": 1, "k2": 0, "k3": -3}
	if v := mustDecode[map[string]int64](cases["map_str_int"]); !reflect.DeepEqual(v, wantMap) {
		panic(fmt.Sprintf("map_str_int got %v", v))
	}
	wantOuter := Outer{
		Title: "from-cinch",
		Inner: Inner{Code: 0, Label: ""},
		Count: 7,
		Extra: Inner{Code: -3, Label: "nested"},
	}
	if v := mustDecode[Outer](cases["struct_outer"]); v != wantOuter {
		panic(fmt.Sprintf("struct_outer got %+v", v))
	}
	wantPerson := Person{
		Name:   "Grace",
		Age:    85,
		Active: true,
		Score:  98.5,
		Tag:    []byte{0xde, 0xad, 0xbe, 0xef},
		Scores: []int64{0, 100, -5},
		Meta:   map[string]string{"lang": "cinch", "fmt": "gob"},
	}
	if v := mustDecode[Person](cases["struct_person"]); !reflect.DeepEqual(v, wantPerson) {
		panic(fmt.Sprintf("struct_person got %+v", v))
	}
	wantArr := WithArray{Id: 42, Fixed: [3]int64{0, 0, 0}, Note: "zero-array"}
	if v := mustDecode[WithArray](cases["struct_with_array"]); v != wantArr {
		panic(fmt.Sprintf("struct_with_array got %+v", v))
	}

	// Verify multi-message stream of Points (reusing type descriptor).
	decPts := gob.NewDecoder(bytes.NewReader(cases["effect_stream_points"]))
	wantPts := []Point{{X: 11, Y: -22}, {X: 0, Y: 99}, {X: 0, Y: 0}}
	for i, w := range wantPts {
		var p Point
		if err := decPts.Decode(&p); err != nil {
			panic(fmt.Sprintf("stream point %d decode: %v", i, err))
		}
		if p != w {
			panic(fmt.Sprintf("stream point %d got %+v want %+v", i, p, w))
		}
	}
	var eofCheck Point
	if err := decPts.Decode(&eofCheck); err != io.EOF {
		panic(fmt.Sprintf("expected EOF on point stream, got %v", err))
	}

	// Verify multi-message mixed stream (reusing Point descriptor).
	decMix := gob.NewDecoder(bytes.NewReader(cases["effect_stream_mixed"]))
	var m0 int64
	var m1 string
	var m2 Outer
	var m3, m4 Point
	if err := decMix.Decode(&m0); err != nil || m0 != math.MinInt64 {
		panic(fmt.Sprintf("mixed[0]: %v %d", err, m0))
	}
	if err := decMix.Decode(&m1); err != nil || m1 != "hello-go" {
		panic(fmt.Sprintf("mixed[1]: %v %q", err, m1))
	}
	if err := decMix.Decode(&m2); err != nil || m2 != wantOuter {
		panic(fmt.Sprintf("mixed[2]: %v %+v", err, m2))
	}
	if err := decMix.Decode(&m3); err != nil || m3 != (Point{X: 11, Y: -22}) {
		panic(fmt.Sprintf("mixed[3]: %v %+v", err, m3))
	}
	if err := decMix.Decode(&m4); err != nil || m4 != (Point{X: 0, Y: 99}) {
		panic(fmt.Sprintf("mixed[4]: %v %+v", err, m4))
	}
	if err := decMix.Decode(&eofCheck); err != io.EOF {
		panic(fmt.Sprintf("expected EOF on mixed stream, got %v", err))
	}
	fmt.Println("GO_INTEROP_OK: 18/18 Cinch-encoded streams decoded cleanly by Go encoding/gob")
}
"#;

    std::fs::write(dir.join("verify_gob.go"), go_verifier).expect("write Go verifier");
    let go_out = Command::new("go")
        .args(["run", "verify_gob.go"])
        .current_dir(&dir)
        .env("GOCACHE", "/tmp/go-cache")
        .env("GOTELEMETRY", "off")
        .output()
        .expect("run Go encoding/gob verifier");
    let _ = orig_cwd;
    if !go_out.status.success() {
        let cinch_out = std::fs::read_to_string(dir.join("cinch_gob_out.txt")).unwrap_or_default();
        common::cleanup(&dir);
        panic!(
            "Go encoding/gob failed to decode Cinch-encoded stream!\nstdout: {}\nstderr: {}\ncinch_gob_out:\n{}",
            String::from_utf8_lossy(&go_out.stdout),
            String::from_utf8_lossy(&go_out.stderr),
            cinch_out
        );
    }
    common::cleanup(&dir);
}

/// 3. Streaming Effect.Gob roundtrip: type-ID reuse, 1-byte chunked reader, short-write writer,
///    clean EOF vs truncation, typed field helpers, and error diagnostics.
#[test]
fn gob_effect_stream_multi_message_roundtrip() {
    let main = common::cinch_corpus::source("lib_gob", "gob_effect_stream_multi_message_roundtrip");

    let dir = gob_project("gob_effect", main);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "Effect.Gob test failed at step {code}");
}

/// 4. Malformed, truncated, overflow, unknown-type, duplicate-type, cyclic, and corrupt streams
///    are rejected cleanly by both `Text.Gob` and `Effect.Gob`.
#[test]
fn gob_rejects_malformed_and_corrupt_streams() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/gob-vectors.json")).unwrap();
    let invalid = fixture["invalid"].as_array().unwrap();
    assert_eq!(invalid.len(), 18, "expected 18 invalid gob vectors");

    let mut checks = Vec::new();
    for row in invalid {
        let hex = lit(row["hex"].as_str().unwrap());
        let reason = lit(row["reason"].as_str().unwrap());
        checks.push(format!("check-invalid {hex} {reason}"));
    }

    let main = common::cinch_corpus::fill(&common::cinch_corpus::source("lib_gob", "gob_rejects_malformed_and_corrupt_streams"), &[("_p0", &(checks.join(",\n    ")).to_string())]);

    let dir = gob_project("gob_invalid", &main);
    let code = common::run(&dir, "Main.cinch");
    common::cleanup(&dir);
    assert_eq!(code, 200, "invalid vector check failed at 1-based index {code}");
}

/// 5. Every public and private declaration in Text.Gob and Effect.Gob has canonical documentation.
#[test]
fn gob_declarations_have_canonical_documentation() {
    common::assert_documented("Text.Gob", include_str!("../prelude/text/gob.cinch"));
    common::assert_documented("Effect.Gob", include_str!("../prelude/effect/gob.cinch"));
}
