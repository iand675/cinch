//! Canonical documentation and real public-CLI quoted-printable runtime regressions.

#[path = "common/corpus_frontend.rs"]
mod corpus_frontend;
#[path = "common/corpus_runner.rs"]
mod corpus_runner;

fn qp_bool(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

fn qp_generated_cases(repo: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/quoted-printable-vectors.json")).unwrap();
    let header =
        std::fs::read_to_string(repo.join("tooling/data/quoted-printable-consumer.cinchpart"))
            .unwrap();
    let mut cases = std::collections::BTreeMap::new();
    for (family, width) in [("values", 64usize), ("readers", 8usize), ("writers", 8usize)] {
        let all = data[family].as_array().unwrap();
        for offset in (0..all.len()).step_by(width) {
            let key = format!("{family}-{offset:04}");
            if !matches!(
                key.as_str(),
                "values-0000" | "values-0256" | "values-0896" | "readers-0000" | "writers-0000"
            ) {
                continue;
            }
            let rows = &all[offset..(offset + width).min(all.len())];
            let mut expressions = Vec::with_capacity(rows.len());
            for row in rows {
                let expr = match family {
                    "values" => format!(
                        "value-is {} {} {} {} {}",
                        corpus_runner::cinch_byte_literal(row["input"].as_str().unwrap()),
                        corpus_runner::cinch_byte_literal(row["text"].as_str().unwrap()),
                        corpus_runner::cinch_byte_literal(row["binary"].as_str().unwrap()),
                        corpus_runner::cinch_byte_literal(row["decoded"].as_str().unwrap()),
                        corpus_runner::cinch_literal(row["error"].as_str().unwrap()),
                    ),
                    "readers" => {
                        let steps: Vec<String> = row["steps"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|s| {
                                format!(
                                    "({}, ({}, ({}, {})))",
                                    s["request"],
                                    corpus_runner::cinch_byte_literal(
                                        s["output"].as_str().unwrap()
                                    ),
                                    corpus_runner::cinch_literal(s["error"].as_str().unwrap()),
                                    s["source"],
                                )
                            })
                            .collect();
                        format!(
                            "reader-is {} {} ({}) {}",
                            corpus_runner::cinch_byte_literal(row["input"].as_str().unwrap()),
                            row["chunk"],
                            row["fail_at"],
                            corpus_runner::list_of(&steps),
                        )
                    }
                    "writers" => {
                        let raw_steps = row["steps"].as_array().unwrap();
                        let steps: Vec<String> = raw_steps
                            .iter()
                            .map(|s| {
                                format!(
                                    "({}, ({}, ({}, ({}, {}))))",
                                    corpus_runner::cinch_byte_literal(
                                        s["input"].as_str().unwrap()
                                    ),
                                    qp_bool(s["binary"].as_bool().unwrap()),
                                    s["accepted"],
                                    corpus_runner::cinch_literal(s["error"].as_str().unwrap()),
                                    corpus_runner::cinch_byte_literal(
                                        s["output"].as_str().unwrap()
                                    ),
                                )
                            })
                            .collect();
                        let finish = !raw_steps
                            .iter()
                            .any(|s| !s["error"].as_str().unwrap().is_empty());
                        format!(
                            "writer-is ({}) {} {} {} {}",
                            row["limit"],
                            corpus_runner::list_of(&steps),
                            qp_bool(finish),
                            corpus_runner::cinch_literal(row["close_error"].as_str().unwrap()),
                            corpus_runner::cinch_byte_literal(row["output"].as_str().unwrap()),
                        )
                    }
                    _ => unreachable!(),
                };
                expressions.push(expr);
            }
            let mut source = header.clone();
            for (i, expr) in expressions.iter().enumerate() {
                let name = corpus_runner::fixture_name(i);
                source.push_str(&format!(
                    "\n  -- | Validate independent {family} fixture {}.\n\
                     \x20 {name} :: forall r. using (io :: Io r) => Unit ->{{IO r}} Bool\n\
                     \x20 {name} unit = {expr}\n",
                    offset + i
                ));
            }
            let mut res = String::from("0");
            for i in (0..expressions.len()).rev() {
                let name = corpus_runner::fixture_name(i);
                res = format!("if {name} () then {res} else {}", i + 1);
            }
            source.push_str(&format!(
                "\n  -- | Run this bounded fixture group and the linked independent kernel oracle.\n\
                 \x20 main :: Unit ->{{IO r}} Int\n\
                 \x20 main unit = with (io = newIO ()) in\n\
                 \x20   if eq-i32 (raw-kernel-check 0) 0 then {res} else 250\n"
            ));
            cases.insert(key, source);
        }
    }
    cases.insert(
        "ownership".into(),
        format!(
            "{header}\n{}",
            std::fs::read_to_string(repo.join("tooling/data/quoted-printable-ownership.cinchpart"))
                .unwrap()
        ),
    );
    cases
}

fn build_qp_fixture_objects(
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
    let qp_path = probe.join("Text.QuotedPrintable.cinch");
    let qp_src = std::fs::read_to_string(&qp_path).unwrap();
    assert!(qp_src.contains("classify-sixteen-mask ::"));
    let export_re = regex::Regex::new(r"(?m)^(\s*export\s+)").unwrap();
    let qp_src = export_re
        .replace(&qp_src, "${1}classify-sixteen-mask, ")
        .into_owned();
    std::fs::write(&qp_path, qp_src).unwrap();
    std::fs::write(
        probe.join("Main.cinch"),
        r#"-- | Root pure-Cinch Text.QuotedPrintable SIMD kernel for foreign-object oracle verification.
module Main where
  import Data.Bytes
  import Data.Machine
  import Data.Wide
  import Text.QuotedPrintable
  -- | Non-inlinable wrapper around Text.QuotedPrintable.classify-sixteen-mask.
  #[noinline]
  probe-classify :: U128 -> U8 -> I64 -> U32
  probe-classify v m k = if lt-i64 k 0 then probe-classify v m (wrapping-add-i64 k 1) else classify-sixteen-mask v m
  -- | Keep pure-Cinch classify-sixteen-mask reachable in emitted LLVM IR with dynamic inputs.
  main :: Int
  main =
    let b = bytes-new 16 in
    int-from-i64 (u32-to-i64 (probe-classify (bytes-load-u128-at b 0) (bytes-get-u8-at b 0) 0))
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
        "__qp_probe_main",
    );
    let (cls_sym, cls_ret, cls_params) =
        corpus_runner::find_probe_fn(&ir, "Main.probe-classify");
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
    ir.push_str(&format!(
        "\ndefine i32 @qp_fixture_classify16(i64 %0, i64 %1, i8 %2) {{\n\
           %lo = zext i64 %0 to i128\n\
           %hi = zext i64 %1 to i128\n\
           %sh = shl i128 %hi, 64\n\
           %v = or i128 %lo, %sh\n\
         {cls_m}\
           %r = call {cls_ret} @\"{cls_sym}\"(i128 %v, {cls_m_arg}, i64 0)\n\
         {cls_ret_conv}\
         }}\n"
    ));
    let kernel_ll = work.join("classifier.ll");
    let classifier_o = work.join("classifier.o");
    let fixture_o = work.join("fixture.o");
    std::fs::write(&kernel_ll, ir).unwrap();
    let clang = corpus_runner::clang_bin();
    for (src, obj) in [
        (kernel_ll, &classifier_o),
        (repo.join("tooling/data/quoted-printable-fixture.c"), &fixture_o),
    ] {
        corpus_runner::run_cmd(
            &[
                clang.clone(),
                "-O2".into(),
                "-c".into(),
                src.to_string_lossy().into_owned(),
                "-o".into(),
                obj.to_string_lossy().into_owned(),
            ],
            work,
            &[],
        );
    }
    (fixture_o, classifier_o)
}

/// Keep generated sources, foreign objects and diagnostics when a qualification fails.
struct QualificationDirectory(Option<tempfile::TempDir>);

impl QualificationDirectory {
    /// Borrow the owned project while retaining cleanup responsibility.
    fn path(&self) -> &std::path::Path {
        self.0.as_ref().unwrap().path()
    }
}

impl Drop for QualificationDirectory {
    /// Retain the complete project during unwinding so a failed consumer can be replayed.
    fn drop(&mut self) {
        if std::thread::panicking() {
            if let Some(directory) = self.0.take() {
                eprintln!(
                    "retained failed quoted-printable qualification: {}",
                    directory.keep().display()
                );
            }
        }
    }
}

/// Every public/private codec, adapter and constructor has canonical prose.
#[test]
fn quoted_printable_declarations_have_canonical_documentation() {
    for (module, source) in [
        (
            "Text.QuotedPrintable",
            include_str!("../prelude/text/quoted-printable.cinch"),
        ),
        (
            "Effect.QuotedPrintable",
            include_str!("../prelude/effect/quoted-printable.cinch"),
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

/// Execute the committed fixtures through the selected public CLI under both heap profiles.
#[test]
fn selected_cli_executes_quoted_printable_with_normal_and_poison_profiles() {
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::Path;

    let compiler_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repository = compiler_root.parent().unwrap();
    let runtime = compiler_root.join("runtime/target/release/libcinchruntime.a");
    let work = QualificationDirectory(Some(tempfile::tempdir().unwrap()));
    let frontend = corpus_frontend::Frontend::selected(&runtime);

    let cases = qp_generated_cases(repository);
    let first_src = cases.values().next().unwrap();
    let (closure, ordered) = corpus_runner::source_closure(repository, first_src, &BTreeMap::new());
    for (name, path) in &closure {
        std::fs::copy(path, work.path().join(format!("{name}.cinch"))).unwrap();
    }
    let (fixture_o, classifier_o) = build_qp_fixture_objects(repository, work.path());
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
        "values-0000",
        "values-0256",
        "values-0896",
        "readers-0000",
        "writers-0000",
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
            &[&fixture_o, &classifier_o],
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
    assert_eq!(rows.len(), 6);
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
