//! Canonical documentation and real public-CLI MIME runtime regressions.

#[path = "common/corpus_frontend.rs"]
mod corpus_frontend;
#[path = "common/corpus_runner.rs"]
mod corpus_runner;

fn mime_byte_literal(hex: &str) -> String {
    let data = corpus_runner::hex_decode(hex);
    if data.len() > 256 && std::str::from_utf8(&data).is_err() {
        let pieces: Vec<String> = data
            .chunks(64)
            .map(|chunk| corpus_runner::cinch_byte_literal(&corpus_runner::hex_encode(chunk)))
            .collect();
        return format!("(fixture-wire {})", corpus_runner::list_of(&pieces));
    }
    corpus_runner::cinch_byte_literal(hex)
}

fn mime_trace_digest(events: &[serde_json::Value]) -> u64 {
    let mut value: u64 = 14695981039346656037;
    let mix = |value: &mut u64, data: &[u8]| {
        for &b in data {
            *value = (*value ^ u64::from(b)).wrapping_mul(1099511628211);
        }
    };
    let word = |value: &mut u64, n: u64| mix(value, &n.to_le_bytes());
    for (identity, event) in events.iter().enumerate() {
        let label = corpus_runner::hex_decode(event["charset"].as_str().unwrap());
        let data = corpus_runner::hex_decode(event["input"].as_str().unwrap());
        mix(&mut value, &[1]);
        word(&mut value, identity as u64);
        word(&mut value, label.len() as u64);
        mix(&mut value, &label);
        word(&mut value, data.len() as u64);
        mix(&mut value, &data);
        for row in event["reads"].as_array().unwrap() {
            let out = corpus_runner::hex_decode(row["output"].as_str().unwrap());
            let err = row["error"].as_str().unwrap();
            let status = if err == "EOF" {
                1
            } else if !err.is_empty() {
                2
            } else {
                0
            };
            mix(&mut value, &[2]);
            word(&mut value, identity as u64);
            word(&mut value, row["request"].as_u64().unwrap());
            word(&mut value, out.len() as u64);
            word(&mut value, status);
            mix(&mut value, &out);
        }
        if let Some(copies) = event.get("copies").and_then(|c| c.as_array()) {
            for row in copies {
                let out = corpus_runner::hex_decode(row["output"].as_str().unwrap());
                let err = row["error"].as_str().unwrap();
                let status = if !err.is_empty() { 2 } else { 0 };
                mix(&mut value, &[3]);
                word(&mut value, identity as u64);
                word(&mut value, out.len() as u64);
                word(&mut value, status);
                mix(&mut value, &out);
            }
        }
    }
    value
}

fn mime_pair_list(pairs: &serde_json::Value) -> String {
    let Some(arr) = pairs.as_array() else {
        return "Nil".to_owned();
    };
    let items: Vec<String> = arr
        .iter()
        .map(|p| {
            format!(
                "({}, {})",
                mime_byte_literal(p["key"].as_str().unwrap()),
                mime_byte_literal(p["value"].as_str().unwrap())
            )
        })
        .collect();
    corpus_runner::list_of(&items)
}

fn mime_bool(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

fn mime_decode_expr(row: &serde_json::Value) -> String {
    format!(
        "decode-is {} {} {} {} {} {}",
        mime_bool(row["header"].as_bool().unwrap()),
        mime_byte_literal(row["input"].as_str().unwrap()),
        corpus_runner::cinch_literal(row["callback"].as_str().unwrap()),
        mime_byte_literal(row["output"].as_str().unwrap()),
        corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
        mime_trace_digest(row["events"].as_array().unwrap()),
    )
}

fn mime_generated_cases(repo: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/mime-vectors.json")).unwrap();
    let header = std::fs::read_to_string(repo.join("tooling/data/mime-consumer.cinchpart")).unwrap();
    let wire_lit =
        std::fs::read_to_string(repo.join("tooling/data/mime-wire-literal.cinchpart")).unwrap();
    let mut result = std::collections::BTreeMap::new();
    let width = 32usize;
    for family in ["media", "formats", "encoded", "writes"] {
        let all = data[family].as_array().unwrap();
        let rows = &all[..width.min(all.len())];
        let mut expressions = Vec::with_capacity(rows.len());
        for row in rows {
            let expr = match family {
                "media" => format!(
                    "media-is {} {} {} {} {}",
                    mime_byte_literal(row["input"].as_str().unwrap()),
                    mime_byte_literal(row["base"].as_str().unwrap()),
                    mime_bool(row["parameters"].is_null()),
                    mime_pair_list(&row["parameters"]),
                    corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
                ),
                "formats" => format!(
                    "format-is {} {} {}",
                    mime_byte_literal(row["base"].as_str().unwrap()),
                    mime_pair_list(&row["parameters"]),
                    mime_byte_literal(row["output"].as_str().unwrap()),
                ),
                "encoded" => format!(
                    "encode-is {} {} {} {}",
                    row["encoding"],
                    mime_byte_literal(row["charset"].as_str().unwrap()),
                    mime_byte_literal(row["input"].as_str().unwrap()),
                    mime_byte_literal(row["output"].as_str().unwrap()),
                ),
                "writes" => {
                    if row["header"].as_bool().unwrap() {
                        format!(
                            "header-write-is {} ({}) {} {}",
                            mime_byte_literal(row["input"].as_str().unwrap()),
                            row["budget"],
                            mime_byte_literal(row["output"].as_str().unwrap()),
                            corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
                        )
                    } else {
                        format!(
                            "write-is {} {} {} ({}) {} {}",
                            row["encoding"],
                            mime_byte_literal(row["charset"].as_str().unwrap()),
                            mime_byte_literal(row["input"].as_str().unwrap()),
                            row["budget"],
                            mime_byte_literal(row["output"].as_str().unwrap()),
                            corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
                        )
                    }
                }
                _ => unreachable!(),
            };
            expressions.push(expr);
        }
        let mut source = header.clone();
        if expressions.iter().any(|e| e.contains("fixture-wire ")) {
            source.push('\n');
            source.push_str(&wire_lit);
        }
        for (i, expr) in expressions.iter().enumerate() {
            let name = corpus_runner::fixture_name(i);
            source.push_str(&format!(
                "\n  -- | Validate independent {family} case {i}.\n\
                 \x20 {name} :: forall r. using (io :: Io r) => Unit ->{{IO r}} Bool\n\
                 \x20 {name} unit = {expr}\n"
            ));
        }
        let mut answer = String::from("0");
        for i in (0..rows.len()).rev() {
            let name = corpus_runner::fixture_name(i);
            answer = format!("if {name} () then {answer} else {}", i + 1);
        }
        source.push_str(&format!(
            "\n  -- | Run exact fixture observations and the actual foreign vector/copy oracle.\n\
             \x20 main :: Unit ->{{IO r}} Int\n\
             \x20 main unit = with (io = newIO ()) in\n\
             \x20   if eq-i32 (raw-kernel-check 0) 0 then {answer} else 250\n"
        ));
        result.insert(format!("{family}-0000"), source);
    }

    // decoded-callbacks
    let mut selected = Vec::new();
    let mut policies = std::collections::HashSet::new();
    for row in data["decoded"].as_array().unwrap() {
        let cb = row["callback"].as_str().unwrap().to_owned();
        if !row["events"].as_array().unwrap().is_empty() && policies.insert(cb) {
            selected.push(row);
        }
    }
    let mut cb_source = header.clone();
    for (i, row) in selected.iter().enumerate() {
        let name = corpus_runner::fixture_name(i);
        cb_source.push_str(&format!(
            "\n  -- | Validate representative callback capability {}.\n\
             \x20 {name} :: forall r. using (io :: Io r) => Unit ->{{IO r}} Bool\n\
             \x20 {name} unit = {}\n",
            row["callback"].as_str().unwrap(),
            mime_decode_expr(row)
        ));
    }
    let mut cb_ans = String::from("0");
    for i in (0..selected.len()).rev() {
        let name = corpus_runner::fixture_name(i);
        cb_ans = format!("if {name} () then {cb_ans} else {}", i + 1);
    }
    cb_source.push_str(&format!(
        "\n  -- | Exercise every callback capability with the actual selected foreign kernel objects.\n\
         \x20 main :: Unit ->{{IO r}} Int\n\
         \x20 main unit = with (io = newIO ()) in\n\
         \x20   if eq-i32 (raw-kernel-check 0) 0 then {cb_ans} else 250\n"
    ));
    result.insert("decoded-callbacks".into(), cb_source);

    // registry
    let mut reg_source = header.clone();
    let reg_rows = data["registry"].as_array().unwrap();
    for (i, row) in reg_rows.iter().enumerate() {
        let name = corpus_runner::fixture_name(i);
        let following = if i + 1 < reg_rows.len() {
            format!("{} next", corpus_runner::fixture_name(i + 1))
        } else {
            "True".into()
        };
        let same = if i + 1 < reg_rows.len() {
            format!("{} registry", corpus_runner::fixture_name(i + 1))
        } else {
            "True".into()
        };
        reg_source.push_str(&format!(
            "\n  -- | Validate independent explicit association step {i}.\n\
             \x20 {name} :: MimeRegistry -> Bool\n"
        ));
        match row["operation"].as_str().unwrap() {
            "add" => reg_source.push_str(&format!(
                "  {name} registry = case registry-add-is {} {} {} registry of (matched, next) -> matched && {following}\n",
                mime_byte_literal(row["extension"].as_str().unwrap()),
                mime_byte_literal(row["type"].as_str().unwrap()),
                corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
            )),
            "type" => reg_source.push_str(&format!(
                "  {name} registry = same (mime-registry-type {} registry) {} && {same}\n",
                mime_byte_literal(row["extension"].as_str().unwrap()),
                mime_byte_literal(row["output"].as_str().unwrap()),
            )),
            _ => {
                let exts: Vec<String> = row["extensions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|v| mime_byte_literal(v.as_str().unwrap()))
                    .collect();
                reg_source.push_str(&format!(
                    "  {name} registry = registry-extensions-is {} {} {} registry && {same}\n",
                    mime_byte_literal(row["type"].as_str().unwrap()),
                    corpus_runner::list_of(&exts),
                    corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
                ));
            }
        }
    }
    reg_source.push_str(
        "\n  -- | Run the complete historical association trace from an explicit empty context.\n\
         \x20 main :: Int\n\
         \x20 main = if fixture-aa mime-registry-empty then 0 else 1\n",
    );
    result.insert("registry".into(), reg_source);

    // ownership
    let ownership = format!(
        "{header}\n{}\n{}\n{}",
        std::fs::read_to_string(repo.join("tooling/data/mime-ownership.cinchpart")).unwrap(),
        std::fs::read_to_string(repo.join("tooling/data/mime-writer-continuation.cinchpart"))
            .unwrap(),
        std::fs::read_to_string(repo.join("tooling/data/mime-reader-reuse.cinchpart")).unwrap(),
    );
    result.insert("ownership".into(), ownership);
    result
}

fn build_mime_fixture_objects(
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
    let mime_path = probe.join("Text.Mime.cinch");
    let mime_src = std::fs::read_to_string(&mime_path).unwrap();
    assert!(mime_src.contains("classify-sixteen-mask ::") && mime_src.contains("lower-sixteen ::"));
    let export_re = regex::Regex::new(r"(?m)^(\s*export\s+)").unwrap();
    let mime_src = export_re
        .replace(&mime_src, "${1}classify-sixteen-mask, lower-sixteen, ")
        .into_owned();
    std::fs::write(&mime_path, mime_src).unwrap();
    std::fs::write(
        probe.join("Main.cinch"),
        r#"-- | Root pure-Cinch Text.Mime SIMD kernels for foreign-object oracle verification.
module Main where
  import Data.Bytes
  import Data.Machine
  import Data.Wide
  import Text.Mime
  -- | Non-inlinable wrapper around Text.Mime.classify-sixteen-mask.
  #[noinline]
  probe-classify :: U128 -> U8 -> I64 -> U32
  probe-classify v m k = if lt-i64 k 0 then probe-classify v m (wrapping-add-i64 k 1) else classify-sixteen-mask v m
  -- | Non-inlinable wrapper around Text.Mime.lower-sixteen.
  #[noinline]
  probe-lower :: U128 -> I64 -> U128
  probe-lower v k = if lt-i64 k 0 then probe-lower v (wrapping-add-i64 k 1) else lower-sixteen v
  -- | Keep both pure-Cinch SIMD kernels reachable in emitted LLVM IR.
  main :: Int
  main =
    let b = bytes-new 16 in
    let v = bytes-load-u128-at b 0 in
    let m = bytes-get-u8-at b 0 in
    int-from-i64 (wrapping-add-i64 (u32-to-i64 (probe-classify v m 0)) (wrapping-u64-to-i64 (wrapping-u128-to-u64 (probe-lower v 0))))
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
        "__mime_probe_main",
    );
    let (cls_sym, cls_ret, cls_params) = corpus_runner::find_probe_fn(&ir, "Main.probe-classify");
    let cls_m = if cls_params[1] == "i64" {
        "  %m = zext i8 %2 to i64\n"
    } else {
        ""
    };
    let cls_m_arg = if cls_params[1] == "i64" { "i64 %m" } else { "i8 %2" };
    let cls_ret_conv = if cls_ret == "i64" {
        "  %r32 = trunc i64 %r to i32\n  ret i32 %r32\n"
    } else {
        "  ret i32 %r\n"
    };
    let (low_sym, _, _) = corpus_runner::find_probe_fn(&ir, "Main.probe-lower");
    ir.push_str(&format!(
        "\ndefine i32 @mime_fixture_classify16(i64 %0, i64 %1, i8 %2) {{\n\
           %lo = zext i64 %0 to i128\n\
           %hi = zext i64 %1 to i128\n\
           %sh = shl i128 %hi, 64\n\
           %v = or i128 %lo, %sh\n\
         {cls_m}\
           %r = call {cls_ret} @\"{cls_sym}\"(i128 %v, {cls_m_arg}, i64 0)\n\
         {cls_ret_conv}\
         }}\n\
         define i64 @mime_fixture_lower8(i64 %0) {{\n\
           %v = zext i64 %0 to i128\n\
           %r = call i128 @\"{low_sym}\"(i128 %v, i64 0)\n\
           %out = trunc i128 %r to i64\n\
           ret i64 %out\n\
         }}\n"
    ));
    let kernel_ll = work.join("kernels.ll");
    let kernels_o = work.join("kernels.o");
    let fixture_o = work.join("fixture.o");
    std::fs::write(&kernel_ll, ir).unwrap();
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
    corpus_runner::run_cmd(
        &[
            clang,
            "-O2".into(),
            "-fno-vectorize".into(),
            "-fno-slp-vectorize".into(),
            "-c".into(),
            repo.join("tooling/data/mime-fixture.c")
                .to_string_lossy()
                .into_owned(),
            "-o".into(),
            fixture_o.to_string_lossy().into_owned(),
        ],
        work,
        &[],
    );
    (fixture_o, kernels_o)
}

/// Every public/private codec, adapter and constructor has canonical prose.
#[test]
fn mime_declarations_have_canonical_documentation() {
    for (module, source) in [
        ("Text.Mime", include_str!("../prelude/text/mime.cinch")),
        ("Effect.Mime", include_str!("../prelude/effect/mime.cinch")),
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

/// Execute the committed fixtures through the selected public CLI under both heap profiles.
#[test]
fn selected_cli_executes_mime_with_normal_and_poison_profiles() {
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::Path;

    let compiler_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repository = compiler_root.parent().unwrap();
    let runtime = compiler_root.join("runtime/target/release/libcinchruntime.a");
    let work = tempfile::tempdir().unwrap();
    let frontend = corpus_frontend::Frontend::selected(&runtime);

    let cases = mime_generated_cases(repository);
    let first_src = cases.values().next().unwrap();
    let (closure, ordered) = corpus_runner::source_closure(repository, first_src, &BTreeMap::new());
    for (name, path) in &closure {
        std::fs::copy(path, work.path().join(format!("{name}.cinch"))).unwrap();
    }
    let (fixture_o, kernels_o) = build_mime_fixture_objects(repository, work.path());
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

    let module_prefix: String = ordered
        .iter()
        .map(|m| std::fs::read_to_string(work.path().join(format!("{m}.cinch"))).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    let selected = [
        "media-0000",
        "formats-0000",
        "encoded-0000",
        "decoded-callbacks",
        "writes-0000",
        "registry",
        "ownership",
    ];
    let mut runs = Vec::new();
    for name in selected {
        let src = &cases[name];
        std::fs::write(work.path().join("Main.cinch"), src).unwrap();
        std::fs::write(
            work.path().join("bundle.source"),
            format!("{module_prefix}\n{src}"),
        )
        .unwrap();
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
