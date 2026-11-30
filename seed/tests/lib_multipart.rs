//! Canonical documentation and real public-CLI multipart runtime regressions.

#[path = "common/corpus_frontend.rs"]
mod corpus_frontend;
#[path = "common/corpus_runner.rs"]
mod corpus_runner;

fn mp_error_code(err: &str) -> u64 {
    match err {
        "" => 0,
        "header failure" => 1,
        "body failure" => 2,
        "first error" => 3,
        "last error" => 4,
        "footer failure" => 5,
        other => panic!("unknown multipart callback error: {other}"),
    }
}

fn mp_fingerprint(data: &[u8], mut value: u64) -> u64 {
    for &b in data {
        value = (value ^ u64::from(b)).wrapping_mul(1099511628211);
    }
    value
}

fn mp_trace_fingerprint(events: &[serde_json::Value]) -> u64 {
    let mut value: u64 = 14695981039346656037;
    for event in events {
        let offer = corpus_runner::hex_decode(event["offer"].as_str().unwrap());
        let mut data = Vec::with_capacity(offer.len() + 24);
        data.extend_from_slice(&(offer.len() as u64).to_le_bytes());
        data.extend_from_slice(&offer);
        data.extend_from_slice(&event["count"].as_u64().unwrap().to_le_bytes());
        data.extend_from_slice(&mp_error_code(event["error"].as_str().unwrap()).to_le_bytes());
        value = mp_fingerprint(&data, value);
    }
    value
}

fn mp_source_fingerprint(events: &[serde_json::Value]) -> u64 {
    let mut value: u64 = 14695981039346656037;
    for event in events {
        let output = corpus_runner::hex_decode(event["output"].as_str().unwrap());
        let err = event["error"].as_str().unwrap();
        let code: u64 = if err == "EOF" {
            1
        } else if !err.is_empty() {
            2
        } else {
            0
        };
        let mut payload = Vec::with_capacity(output.len() + 24);
        payload.extend_from_slice(&event["request"].as_u64().unwrap().to_le_bytes());
        payload.extend_from_slice(&(output.len() as u64).to_le_bytes());
        payload.extend_from_slice(&output);
        payload.extend_from_slice(&code.to_le_bytes());
        value = mp_fingerprint(&payload, value);
    }
    value
}

fn mp_header_expr(rows: &[serde_json::Value]) -> String {
    let items: Vec<String> = rows
        .iter()
        .map(|row| {
            let vals: Vec<String> = row["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| corpus_runner::cinch_byte_literal(v.as_str().unwrap()))
                .collect();
            format!(
                "({}, {})",
                corpus_runner::cinch_byte_literal(row["key"].as_str().unwrap()),
                corpus_runner::list_of(&vals),
            )
        })
        .collect();
    corpus_runner::list_of(&items)
}

fn mp_expected_parts(row: &serde_json::Value) -> String {
    let mut parts = Vec::new();
    for part in row["parts"].as_array().unwrap() {
        let reads_arr = part["reads"].as_array().unwrap();
        let joined: String = reads_arr
            .iter()
            .map(|r| r["output"].as_str().unwrap())
            .collect();
        assert_eq!(joined, part["body"].as_str().unwrap());
        let reads: Vec<String> = reads_arr
            .iter()
            .map(|r| {
                format!(
                    "(ExpectedRead {} {} {})",
                    r["request"],
                    corpus_runner::cinch_byte_literal(r["output"].as_str().unwrap()),
                    corpus_runner::cinch_literal(r["error"].as_str().unwrap()),
                )
            })
            .collect();
        parts.push(format!(
            "(ExpectedPart {} {} {} {} {})",
            mp_header_expr(part["headers"].as_array().unwrap()),
            corpus_runner::cinch_byte_literal(part["name"].as_str().unwrap()),
            corpus_runner::cinch_byte_literal(part["filename"].as_str().unwrap()),
            corpus_runner::list_of(&reads),
            corpus_runner::cinch_literal(part["close_error"].as_str().unwrap()),
        ));
    }
    corpus_runner::list_of(&parts)
}

fn mp_reader_expr(row: &serde_json::Value) -> String {
    let terminal = match row["terminal"].as_str().unwrap() {
        "failure" => 2,
        "late-eof" => 3,
        _ => 1,
    };
    let raw = if row["raw"].as_bool().unwrap() { "True" } else { "False" };
    let trace = row["source_trace"].as_array().unwrap();
    format!(
        "reader-is {} {} {raw} {} {terminal} {} {} {} {}",
        corpus_runner::cinch_byte_literal(row["input"].as_str().unwrap()),
        corpus_runner::cinch_byte_literal(row["boundary"].as_str().unwrap()),
        row["chunk"],
        mp_expected_parts(row),
        corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
        mp_source_fingerprint(trace),
        trace.len(),
    )
}

fn mp_writer_expr(row: &serde_json::Value) -> String {
    let limits = row["limits"].as_array();
    let failures = row["failures"].as_object().unwrap();
    let max_fail = failures
        .keys()
        .map(|k| k.parse::<usize>().unwrap() + 1)
        .max()
        .unwrap_or(0);
    let size = limits.map_or(0, Vec::len).max(max_fail);
    let mut script = Vec::with_capacity(size);
    for at in 0..size {
        let limit = limits
            .and_then(|arr| arr.get(at))
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-1".to_owned());
        let err = failures
            .get(&at.to_string())
            .and_then(|v| v.as_str())
            .unwrap_or("");
        script.push(format!("(({limit}), {})", mp_error_code(err)));
    }
    let actions: Vec<String> = row["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ev| {
            let count = ev.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
            format!(
                "({}, {count}, {})",
                corpus_runner::cinch_literal(ev["operation"].as_str().unwrap()),
                corpus_runner::cinch_literal(ev["error"].as_str().unwrap()),
            )
        })
        .collect();
    let trace = row["trace"].as_array().unwrap();
    let out_bytes = corpus_runner::hex_decode(row["output"].as_str().unwrap());
    format!(
        "writer-is {} {} {} {} {} {} {} {}",
        corpus_runner::list_of(&script),
        corpus_runner::list_of(&actions),
        trace.len(),
        mp_trace_fingerprint(trace),
        mp_fingerprint(&out_bytes, 14695981039346656037),
        out_bytes.len(),
        corpus_runner::cinch_byte_literal(row["boundary"].as_str().unwrap()),
        corpus_runner::cinch_byte_literal(row["content_type"].as_str().unwrap()),
    )
}

fn mp_expected_read(row: Option<&serde_json::Value>) -> String {
    match row {
        None => "None".to_owned(),
        Some(v) if v.is_null() => "None".to_owned(),
        Some(v) => format!(
            "(Some (ExpectedRead {} {} {}))",
            v["request"],
            corpus_runner::cinch_byte_literal(v["output"].as_str().unwrap()),
            corpus_runner::cinch_literal(v["error"].as_str().unwrap()),
        ),
    }
}

fn mp_expected_file(row: &serde_json::Value) -> String {
    let mut reads = Vec::new();
    if let Some(arr) = row.get("reads").and_then(|v| v.as_array()) {
        for r in arr {
            let val = format!(
                "(ExpectedRead {} {} {})",
                r["request"],
                corpus_runner::cinch_byte_literal(r["output"].as_str().unwrap()),
                corpus_runner::cinch_literal(r["error"].as_str().unwrap()),
            );
            if let Some(offset) = r.get("offset") {
                reads.push(format!("(ExpectedPositioned ({offset}) {val})"));
            } else {
                reads.push(format!("(ExpectedSequential {val})"));
            }
        }
    }
    let seeks: Vec<String> = row
        .get("seeks")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|s| {
            format!(
                "(ExpectedSeek ({}) ({}) ({}) {})",
                s["offset"],
                s["whence"],
                s["result"],
                corpus_runner::cinch_literal(s["error"].as_str().unwrap()),
            )
        })
        .collect();
    let opt_str = |key: &str| row.get(key).and_then(|v| v.as_str()).unwrap_or("");
    format!(
        "(ExpectedFile {} {} ({}) {} {} {} {} {} {} {} {} {})",
        corpus_runner::cinch_byte_literal(row["name"].as_str().unwrap()),
        corpus_runner::cinch_byte_literal(row["filename"].as_str().unwrap()),
        row["size"],
        mp_header_expr(row["headers"].as_array().unwrap()),
        corpus_runner::cinch_literal(row["open_error"].as_str().unwrap()),
        corpus_runner::list_of(&reads),
        corpus_runner::list_of(&seeks),
        corpus_runner::cinch_literal(opt_str("close_error")),
        mp_expected_read(row.get("after_close")),
        corpus_runner::cinch_literal(opt_str("close_again_error")),
        corpus_runner::cinch_literal(opt_str("edited_size_open_error")),
        mp_expected_read(row.get("edited_size_read")),
    )
}

fn mp_form_expr(row: &serde_json::Value, wire: &str) -> String {
    let mut fields: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(arr) = row.get("files").and_then(|v| v.as_array()) {
        for f in arr {
            let name = f["name"].as_str().unwrap().to_owned();
            let expr = mp_expected_file(f);
            if let Some((_, list)) = fields.iter_mut().find(|(k, _)| *k == name) {
                list.push(expr);
            } else {
                fields.push((name, vec![expr]));
            }
        }
    }
    let files_items: Vec<String> = fields
        .iter()
        .map(|(name, rows)| {
            format!(
                "({}, {})",
                corpus_runner::cinch_byte_literal(name),
                corpus_runner::list_of(rows)
            )
        })
        .collect();
    let values_items: Vec<String> = row
        .get("values")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|val| {
            let items: Vec<String> = val["values"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| corpus_runner::cinch_byte_literal(i.as_str().unwrap()))
                .collect();
            format!(
                "({}, {})",
                corpus_runner::cinch_byte_literal(val["name"].as_str().unwrap()),
                corpus_runner::list_of(&items)
            )
        })
        .collect();
    let mut max_parts: i64 = 1000;
    let mut max_headers: i64 = 10000;
    for item in row["policy"].as_str().unwrap().split(',').filter(|s| !s.is_empty()) {
        if let Some((k, v)) = item.split_once('=') {
            match k {
                "multipartmaxparts" => max_parts = v.parse().unwrap(),
                "multipartmaxheaders" => max_headers = v.parse().unwrap(),
                _ => {}
            }
        }
    }
    let reopened: Vec<String> = row
        .get("reopened")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|m| corpus_runner::cinch_literal(m.as_str().unwrap()))
        .collect();
    let opt_str = |key: &str| row.get(key).and_then(|v| v.as_str()).unwrap_or("");
    format!(
        "form-is {} ({}) {} {max_parts} {max_headers} {} {} {} {} {} {} {} {} {}",
        corpus_runner::cinch_byte_literal(wire),
        row["memory"],
        if row["distinct"].as_bool().unwrap() { "True" } else { "False" },
        row["interrupted_close_count"],
        if row["form_present"].as_bool().unwrap() { "True" } else { "False" },
        corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
        corpus_runner::list_of(&values_items),
        corpus_runner::list_of(&files_items),
        corpus_runner::cinch_literal(opt_str("remove_error")),
        corpus_runner::cinch_literal(opt_str("remove_again_error")),
        mp_expected_read(row.get("retained_after_remove")),
        corpus_runner::list_of(&reopened),
    )
}

fn mp_generated_cases(repo: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/multipart-vectors.json")).unwrap();
    let effect_prefix =
        std::fs::read_to_string(repo.join("tooling/data/multipart-consumer.cinchpart")).unwrap();
    let pure_prefix =
        std::fs::read_to_string(repo.join("tooling/data/multipart-pure-consumer.cinchpart"))
            .unwrap();
    let storage_part =
        std::fs::read_to_string(repo.join("tooling/data/multipart-storage.cinchpart")).unwrap();
    let ownership_part =
        std::fs::read_to_string(repo.join("tooling/data/multipart-ownership.cinchpart")).unwrap();

    let form_reader = data["readers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| corpus_runner::hex_decode(row["boundary"].as_str().unwrap()) == b"form-boundary");

    let mut families: Vec<(&str, Vec<String>)> = vec![
        (
            "dispositions",
            data["dispositions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| {
                    format!(
                        "disposition-is {} {} {}",
                        corpus_runner::cinch_byte_literal(row["name"].as_str().unwrap()),
                        corpus_runner::cinch_byte_literal(row["filename"].as_str().unwrap()),
                        corpus_runner::cinch_byte_literal(row["output"].as_str().unwrap()),
                    )
                })
                .collect(),
        ),
        (
            "writers",
            data["writers"]
                .as_array()
                .unwrap()
                .iter()
                .map(mp_writer_expr)
                .collect(),
        ),
        (
            "readers",
            data["readers"]
                .as_array()
                .unwrap()
                .iter()
                .map(mp_reader_expr)
                .collect(),
        ),
        (
            "late-headers",
            data["readers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|r| r["terminal"].as_str() == Some("late-eof"))
                .map(mp_reader_expr)
                .collect(),
        ),
        (
            "forms",
            data["forms"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| mp_form_expr(row, data["form_input"].as_str().unwrap()))
                .collect(),
        ),
    ];
    if let Some(ent) = data.get("entropy").and_then(|v| v.as_array()) {
        families.push((
            "entropy",
            ent.iter()
                .map(|row| {
                    let trace = row["source_trace"].as_array().unwrap();
                    format!(
                        "entropy-is {} {} {} {} {} {} {}",
                        corpus_runner::cinch_byte_literal(row["input"].as_str().unwrap()),
                        if row["terminal"].as_str() == Some("failure") { "True" } else { "False" },
                        row["empty"],
                        corpus_runner::cinch_byte_literal(row["boundary"].as_str().unwrap()),
                        corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
                        mp_source_fingerprint(trace),
                        trace.len(),
                    )
                })
                .collect(),
        ));
        let wr: Vec<String> = data["writer_retention"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| corpus_runner::cinch_byte_literal(v.as_str().unwrap()))
            .collect();
        let mut own = vec![
            "form-value-ownership-is ()".to_owned(),
            "file-memory-ownership-is ()".to_owned(),
            format!("writer-retention-is {}", corpus_runner::list_of(&wr)),
        ];
        if let Some(fr) = form_reader {
            let trace = fr["source_trace"].as_array().unwrap();
            own.push(format!(
                "retained-reader-is {} {} {} {} {} {}",
                corpus_runner::cinch_byte_literal(fr["input"].as_str().unwrap()),
                corpus_runner::cinch_byte_literal(fr["boundary"].as_str().unwrap()),
                mp_expected_parts(fr),
                corpus_runner::cinch_literal(fr["error"].as_str().unwrap()),
                mp_source_fingerprint(trace),
                trace.len(),
            ));
        }
        families.push(("ownership", own));
    }

    let wanted = [
        "dispositions-0288",
        "readers-0000",
        "late-headers-0000",
        "writers-0000",
        "forms-0000",
        "ownership-0000",
        "entropy-0000",
    ];
    let mut cases = std::collections::BTreeMap::new();
    let batch = 32usize;
    for (family, expressions) in families {
        for offset in (0..expressions.len()).step_by(batch) {
            let key = format!("{family}-{offset:04}");
            if !wanted.contains(&key.as_str()) {
                continue;
            }
            let rows = &expressions[offset..(offset + batch).min(expressions.len())];
            let effect_case = family != "dispositions";
            let mut source = if effect_case {
                effect_prefix.clone()
            } else {
                pure_prefix.clone()
            };
            if matches!(family, "forms" | "entropy" | "ownership") {
                source.push_str(&storage_part);
            }
            if matches!(family, "entropy" | "ownership") {
                source.push_str(&ownership_part);
            }
            let region = if effect_case { "(r :: Region)" } else { "r" };
            for (index, expr) in rows.iter().enumerate() {
                let name = corpus_runner::fixture_name(index);
                source.push_str(&format!(
                    "\n  -- | Check independent {family} observation {}.\n\
                     \x20 {name} :: forall {region}. using (io :: Io r) => Unit ->{{IO r, Mut r}} Bool\n\
                     \x20 {name} unit = {expr}\n",
                    offset + index
                ));
            }
            let mut verdict = String::from("0");
            for index in (0..rows.len()).rev() {
                let name = corpus_runner::fixture_name(index);
                verdict = format!("if {name} () then {verdict} else {}", index + 1);
            }
            source.push_str(&format!(
                "\n  -- | Check the actual foreign SIMD/scalar object and all public observations.\n\
                 \x20 main :: Unit ->{{IO r, Mut r}} Int\n\
                 \x20 main unit = with (io = newIO ()) in if eq-i32 (raw-kernels 0) 0 then {verdict} else 250\n"
            ));
            cases.insert(key, source);
        }
    }
    cases
}

fn build_mp_fixture_objects(
    repo: &std::path::Path,
    work: &std::path::Path,
) -> (std::path::PathBuf, std::path::PathBuf) {
    let probe = work.join("_fixture_probe");
    std::fs::create_dir_all(&probe).unwrap();
    for entry in std::fs::read_dir(work).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "cinch") {
            std::fs::copy(&p, probe.join(p.file_name().unwrap())).unwrap();
        }
    }
    let mp_path = probe.join("Text.Multipart.cinch");
    let mp_src = std::fs::read_to_string(&mp_path).unwrap();
    assert!(mp_src.contains("equal-sixteen-mask ::"));
    let export_re = regex::Regex::new(r"(?m)^(\s*export\s+)").unwrap();
    let mp_src = export_re
        .replace(&mp_src, "${1}equal-sixteen-mask, ")
        .into_owned();
    std::fs::write(&mp_path, mp_src).unwrap();
    std::fs::write(
        probe.join("Main.cinch"),
        r#"-- | Root pure-Cinch Text.Multipart SIMD kernel for foreign-object oracle verification.
module Main where
  import Data.Bytes
  import Data.Machine
  import Data.Wide
  import Text.Multipart
  -- | Non-inlinable wrapper around Text.Multipart.equal-sixteen-mask.
  #[noinline]
  probe-equal :: U128 -> U8 -> I64 -> U32
  probe-equal v m k = if lt-i64 k 0 then probe-equal v m (wrapping-add-i64 k 1) else equal-sixteen-mask v m
  -- | Keep pure-Cinch equal-sixteen-mask reachable in emitted LLVM IR.
  main :: Int
  main =
    let b = bytes-new 16 in
    int-from-i64 (u32-to-i64 (probe-equal (bytes-load-u128-at b 0) (bytes-get-u8-at b 0) 0))
"#,
    )
    .unwrap();
    let raw_ir = probe.join("probe.ll");
    corpus_runner::run_cmd(
        &[
            env!("CARGO_BIN_EXE_cinch").to_owned(),
            "emit-ir".into(),
            probe.join("Main.cinch").to_string_lossy().into_owned(),
            "-o".into(),
            raw_ir.to_string_lossy().into_owned(),
        ],
        &probe,
        &[],
    );
    let mut ir = corpus_runner::internalize_probe_ir(
        &std::fs::read_to_string(&raw_ir).unwrap(),
        "__mp_probe_main",
    );
    let (eq_sym, eq_ret, eq_params) = corpus_runner::find_probe_fn(&ir, "Main.probe-equal");
    let eq_m = if eq_params[1] == "i64" {
        "  %m = zext i8 %2 to i64\n"
    } else {
        ""
    };
    let eq_m_arg = if eq_params[1] == "i64" { "i64 %m" } else { "i8 %2" };
    let eq_ret_conv = if eq_ret == "i64" {
        "  %r32 = trunc i64 %r to i32\n  ret i32 %r32\n"
    } else {
        "  ret i32 %r\n"
    };
    ir.push_str(&format!(
        "\ndefine i32 @multipart_equal16(i64 %0, i64 %1, i8 %2) {{\n\
           %lo = zext i64 %0 to i128\n\
           %hi = zext i64 %1 to i128\n\
           %sh = shl i128 %hi, 64\n\
           %v = or i128 %lo, %sh\n\
         {eq_m}\
           %r = call {eq_ret} @\"{eq_sym}\"(i128 %v, {eq_m_arg}, i64 0)\n\
         {eq_ret_conv}\
         }}\n"
    ));
    let kernel_ll = work.join("kernels.ll");
    let kernels_o = work.join("kernels.o");
    let fixture_c = work.join("fixture.c");
    let fixture_o = work.join("fixture.o");
    std::fs::write(&kernel_ll, ir).unwrap();
    std::fs::copy(repo.join("seed/tests/fixtures/multipart-fixture.c"), &fixture_c).unwrap();
    let clang = corpus_runner::clang_bin();
    corpus_runner::run_cmd(
        &[
            clang.clone(),
            "-O2".into(),
            "-c".into(),
            kernel_ll.to_string_lossy().into_owned(),
            "-o".into(),
            kernels_o.to_string_lossy().into_owned(),
        ],
        work,
        &[],
    );
    let mut c_cmd = vec![
        clang,
        "-O2".into(),
        "-fno-vectorize".into(),
        "-fno-slp-vectorize".into(),
    ];
    if cfg!(target_os = "macos") {
        c_cmd.push("-D_DARWIN_C_SOURCE".into());
    }
    c_cmd.extend([
        "-c".into(),
        fixture_c.to_string_lossy().into_owned(),
        "-o".into(),
        fixture_o.to_string_lossy().into_owned(),
    ]);
    corpus_runner::run_cmd(&c_cmd, work, &[]);
    (fixture_o, kernels_o)
}

/// Every public/private scanner, session, backend adapter and constructor has canonical prose.
#[test]
fn multipart_declarations_have_canonical_documentation() {
    for (module, source) in [
        (
            "Text.Multipart",
            include_str!("../prelude/Text/Multipart.cinch"),
        ),
        (
            "Effect.Multipart",
            include_str!("../prelude/Effect/Multipart.cinch"),
        ),
    ] {
        let parsed =
            cinch::cinchdoc::parse_source(source, Some(module), module, None, false).unwrap();
        assert!(parsed.doc.is_some(), "{module}");
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        assert!(parsed.orphans.is_empty(), "{:?}", parsed.orphans);
        let mut declarations = Vec::new();
        cinch::cinchdoc::flatten(&parsed.declarations, &mut declarations);
        for declaration in declarations {
            let doc = declaration
                .doc
                .as_ref()
                .unwrap_or_else(|| panic!("{}: missing canonical documentation", declaration.id));
            assert!(!doc.legacy, "{}", declaration.id);
            let prose = doc.markdown.to_lowercase();
            assert!(!prose.contains("golang") && !prose.contains("go's") && !prose.contains("go "));
        }
    }
}

/// Execute the public CLI against committed values, stream traces and mutation controls under both heap profiles.
#[test]
fn selected_cli_executes_multipart_with_normal_and_poison_profiles() {
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::Path;

    let compiler_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repository = compiler_root.parent().unwrap();
    let runtime = compiler_root.join("runtime/target/release/libcinchruntime.a");
    let work = tempfile::tempdir().unwrap();
    let frontend = corpus_frontend::Frontend::selected(&runtime);

    let cases = mp_generated_cases(repository);
    let mut per_case_modules: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, src) in &cases {
        let (closure, ordered) = corpus_runner::source_closure(repository, src, &BTreeMap::new());
        for (module, path) in &closure {
            std::fs::copy(path, work.path().join(format!("{module}.cinch"))).unwrap();
        }
        per_case_modules.insert(name.clone(), ordered);
    }
    let (fixture_o, kernels_o) = build_mp_fixture_objects(repository, work.path());
    let prepared = match &frontend {
        corpus_frontend::Frontend::Rust(rt) => corpus_runner::PreparedFrontend::prepare_rust(
            std::path::PathBuf::from(env!("CARGO_BIN_EXE_cinch")),
            rt,
            work.path(),
        ),
        corpus_frontend::Frontend::Native(dir) => {
            corpus_runner::PreparedFrontend::prepare_native(dir, true)
        }
    };

    let selected = [
        "dispositions-0288",
        "readers-0000",
        "late-headers-0000",
        "writers-0000",
        "forms-0000",
        "ownership-0000",
        "entropy-0000",
    ];
    let mut runs = Vec::new();
    for name in selected {
        let src = &cases[name];
        let prefix: String = per_case_modules[name]
            .iter()
            .map(|m| std::fs::read_to_string(work.path().join(format!("{m}.cinch"))).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(work.path().join("Main.cinch"), src).unwrap();
        std::fs::write(work.path().join("bundle.source"), format!("{prefix}\n{src}")).unwrap();
        runs.push(prepared.compile_link_and_run_case(
            work.path(),
            name,
            &[&fixture_o, &kernels_o],
            2,
            true,
        ));
    }

    let mut report = json!({
        "format": 1,
        "compiler_host_stack_bytes": corpus_runner::COMPILER_HOST_STACK_BYTES,
        "frontends": { prepared.label: prepared.identity },
        "runs": runs,
    });
    if let Some(init) = prepared.runtime_init {
        report["runtime_initialization"] = init;
    }

    assert_eq!(report["compiler_host_stack_bytes"], 64 * 1024 * 1024);
    frontend.check_identity(&report);
    let rows = report["runs"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    for row in rows {
        assert_eq!(row["frontend"], frontend.label());
        let profiles = row["profiles"].as_array().unwrap();
        assert_eq!(profiles.len(), 2);
        for (profile, (poison, heap)) in profiles.iter().zip([("0", "32M"), ("1", "256M")]) {
            assert_eq!(profile["poison"], poison);
            assert_eq!(profile["heap"], heap);
            assert_eq!(profile["stack"], "8M");
            assert!(profile["stderr"].as_str().unwrap().contains("leaked=0"));
        }
    }
}

/// Find the actual checked body rather than an unrelated intrinsic declaration.
fn multipart_definition<'a>(ir: &'a str, symbol: &str) -> &'a str {
    let marker = format!("@\"{symbol}\"(");
    let mut offset = 0;
    for line in ir.split_inclusive('\n') {
        if line.starts_with("define ") && line.contains(&marker) {
            let end = offset + ir[offset..].find("\n}").unwrap() + 2;
            return &ir[offset..end];
        }
        offset += line.len();
    }
    panic!("missing actual multipart definition {symbol}");
}

/// Follow emitted calls through public aliases and private scanner continuations.
fn multipart_call_path(ir: &str, wanted: &str) -> Option<Vec<String>> {
    let mut pending = vec![vec!["Main.main".to_owned()]];
    let mut seen = std::collections::BTreeSet::new();
    while let Some(path) = pending.pop() {
        let symbol = path.last().unwrap();
        // The native 64-bit calling convention calls the worker directly.
        if symbol.strip_suffix("#cc").unwrap_or(symbol) == wanted {
            multipart_definition(ir, symbol);
            return Some(path);
        }
        if !seen.insert(symbol.clone()) {
            continue;
        }
        for line in multipart_definition(ir, symbol)
            .lines()
            .filter(|line| line.contains("call "))
        {
            for suffix in line.split("@\"").skip(1) {
                let Some((callee, after)) = suffix.split_once('"') else {
                    continue;
                };
                if after.starts_with('(')
                    && (callee.starts_with("Text.Multipart.") || callee.starts_with("Main."))
                {
                    let mut next = path.clone();
                    next.push(callee.to_owned());
                    pending.push(next);
                }
            }
        }
    }
    None
}

/// Complete public scanner and disposition paths produce real little/big-endian foreign objects.
#[test]
fn multipart_public_paths_compile_for_wasm_arm_and_big_endian() {
    let source = [
        include_str!("../prelude/Data/Bytes/Word.cinch"),
        include_str!("../prelude/Data/Unicode/Tables.cinch"),
        include_str!("../prelude/Data/Unicode/Kernel.cinch"),
        include_str!("../prelude/Data/Bytes/Utf8.cinch"),
        include_str!("../prelude/Text/Base64/Encoding.cinch"),
        include_str!("../prelude/Text/Mime.cinch"),
        include_str!("../prelude/Text/Multipart.cinch"),
        include_str!("fixtures/multipart-portable.cinch"),
    ]
    .join("\n");
    // Keep all target IR and object diagnostics if a later assertion fails.
    let directory = tempfile::tempdir().unwrap().keep();
    for (triple, arch, endian) in [
        ("wasm32-unknown-unknown", "wasm32", "little"),
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big"),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions {
            target: Some(triple.into()),
            ..Default::default()
        })
        .unwrap_or_else(|_| {
            assert_eq!(arch, "powerpc64");
            let mut profile = cinch::core::TargetProfile::native();
            profile.triple = triple.into();
            profile.arch = arch.into();
            profile.endian = endian.into();
            profile
        });
        let text = source.clone();
        let ir = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                let program = cinch::driver::check_sources_profile(
                    &text,
                    "multipart-public.cinch",
                    &profile,
                )?;
                cinch::codegen::emit_for(&profile, &program)
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        let file = directory.join(format!("{arch}.ll"));
        std::fs::write(&file, &ir).unwrap();
        for worker in [
            "Text.Multipart.find-byte",
            "Text.Multipart.prefix-at",
            "Text.Multipart.escape-end",
        ] {
            assert!(
                multipart_call_path(&ir, worker).is_some(),
                "missing public path to {worker}; retained {}",
                file.display()
            );
        }
        assert!(ir.contains("<16 x i8>") && ir.contains("bitcast <16 x i1>"));
        if endian == "big" {
            assert!(ir.contains("call i128 @llvm.bswap.i128"));
        }
        let output = std::process::Command::new(
            std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()),
        )
        .args(["-target", triple, "-O2", "-c", "-x", "ir"])
        .arg(&file)
        .arg("-o")
        .arg(file.with_extension("o"))
        .output()
        .unwrap();
        assert!(
            output.status.success(),
            "{triple}: {}\nretained {}",
            String::from_utf8_lossy(&output.stderr),
            directory.display()
        );
    }
}
