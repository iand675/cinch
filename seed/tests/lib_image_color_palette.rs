//! Canonical fixed-palette documentation and selected public compiler runtime regression.
#[path = "common/corpus_frontend.rs"]
mod corpus_frontend;
#[path = "common/corpus_runner.rs"]
mod corpus_runner;

fn prepare_palette_fixture_c(
    vectors_path: &std::path::Path,
    output: &std::path::Path,
) -> serde_json::Value {
    use serde_json::{json, Value};
    let data: Value = serde_json::from_slice(&std::fs::read(vectors_path).unwrap()).unwrap();
    let palettes = data["palettes"].as_array().unwrap();
    let sizes: Vec<usize> = palettes
        .iter()
        .map(|p| p["entries"].as_array().unwrap().len())
        .collect();
    assert_eq!(sizes, vec![256, 216]);
    for p in palettes {
        assert_eq!(p["queries"].as_array().unwrap().len(), 512);
    }
    let nums = |vals: &[u64]| -> String {
        for &v in vals {
            assert!(v <= 65535);
        }
        format!(
            "{{{}}}",
            vals.iter().map(u64::to_string).collect::<Vec<_>>().join(",")
        )
    };
    let extract = |v: &Value| -> Vec<u64> {
        v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect()
    };

    let mut code = String::from(
        "/* Literal independent fixed-palette observations; no expected conversion arithmetic. */\n\
         #include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n\
         static const int64_t entries[2][256][8] = {\n",
    );
    for palette in palettes {
        let rows: Vec<String> = palette["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let mut vals = extract(&row["raw"]);
                vals.extend(extract(&row["rgba"]));
                nums(&vals)
            })
            .collect();
        code.push_str(&format!("{{\n{}\n}},\n", rows.join(",\n")));
    }
    code.push_str("};\nstatic const int64_t queries[2][512][21] = {\n");
    for palette in palettes {
        let entries = palette["entries"].as_array().unwrap();
        let rows: Vec<String> = palette["queries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let idx = row["index"].as_u64().unwrap() as usize;
                let selected = &entries[idx];
                assert_eq!(row["converted"], selected["raw"]);
                assert_eq!(row["modeled"], selected["raw"]);
                let mut vals = extract(&row["query"]);
                vals.push(idx as u64);
                vals.extend(extract(&row["converted"]));
                vals.extend(extract(&selected["rgba"]));
                vals.extend(extract(&row["modeled"]));
                vals.extend(extract(&selected["rgba"]));
                nums(&vals)
            })
            .collect();
        code.push_str(&format!("{{\n{}\n}},\n", rows.join(",\n")));
    }
    code.push_str(
        "};\n\
         static int64_t checked(int64_t value,int64_t bound) { if(value<0 || value>=bound) abort(); return value; }\n\
         int64_t fixed_palette_count(int64_t table,int64_t group) { checked(table,2); checked(group,2); return group==1 ? 512 : (table==0 ? 256 : 216); }\n\
         int64_t fixed_palette_field(int64_t table,int64_t group,int64_t row,int64_t field) {\n\
          checked(table,2); checked(group,2); checked(row,fixed_palette_count(table,group));\n\
          return group==0 ? entries[table][row][checked(field,8)] : queries[table][row][checked(field,21)]; }\n\
         int64_t fixed_palette_owner_count(int32_t unused) { (void)unused; return 32; }\n\
         int32_t fixed_palette_failure(int64_t table,int64_t group,int64_t row) {\n\
          fprintf(stderr,\"fixed-palette-fixture: table=%lld group=%lld row=%lld\\n\",(long long)table,(long long)group,(long long)row); return 0; }\n",
    );
    std::fs::write(output, code).unwrap();
    json!({
        "exact_table_entries": 472,
        "palette_use_queries": 1024,
    })
}

/// Preserve generated sources, original defining interfaces and diagnostics for every outcome.
struct FixedPaletteProject {
    /// The complete project remains owned until its path is retained at the test boundary.
    directory: Option<tempfile::TempDir>,
}

impl FixedPaletteProject {
    /// Create one independent current-compiler project without using a frozen producer cache.
    fn new() -> Self {
        Self {
            directory: Some(
                tempfile::Builder::new()
                    .prefix("cinch-fixed-palette-")
                    .tempdir()
                    .unwrap(),
            ),
        }
    }

    /// Observe the live project path without releasing its cleanup or failure guard.
    fn path(&self) -> &std::path::Path {
        self.directory.as_ref().unwrap().path()
    }
}

impl Drop for FixedPaletteProject {
    /// Keep all source and proof inputs plain; successful outputs can be archived after review.
    fn drop(&mut self) {
        let path = self.directory.take().unwrap().keep();
        let outcome = if std::thread::panicking() {
            "failed"
        } else {
            "completed"
        };
        eprintln!(
            "retained {outcome} fixed-palette project: {}",
            path.display()
        );
    }
}

/// Both public factories and every private fixed-table helper have canonical prose.
#[test]
fn fixed_palette_declarations_have_canonical_documentation() {
    let source =
        include_str!("../prelude/image/color/palette.cinch");
    let parsed = cinch::cinchdoc::parse_source(
        source,
        Some("Image.Color.Palette"),
        "Image.Color.Palette",
        None,
        false,
    )
    .unwrap();
    assert!(parsed.doc.is_some());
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

/// Execute all472 entries/1024 independent palette queries and retained factory aliases with both heaps.
#[test]
fn selected_compiler_executes_fixed_palettes_with_normal_and_poison_profiles() {
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::path::Path;

    let compiler_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repository = compiler_root.parent().unwrap();
    let work = FixedPaletteProject::new();
    let runtime = compiler_root.join("runtime/target/release/libcinchruntime.a");
    let frontend = corpus_frontend::Frontend::selected(&runtime);

    let functional_dir = work.path().join("functional");
    std::fs::create_dir_all(&functional_dir).unwrap();
    let consumer_src = std::fs::read_to_string(
        repository.join("experiments/image-color-palette-v1/consumer.cinch"),
    )
    .unwrap();
    let vectors_path = repository.join("experiments/image-color-palette-v1/vectors.json");
    let (closure, ordered) =
        corpus_runner::source_closure(repository, &consumer_src, &BTreeMap::new());
    for (name, path) in &closure {
        std::fs::copy(path, functional_dir.join(format!("{name}.cinch"))).unwrap();
    }
    std::fs::write(functional_dir.join("Main.cinch"), &consumer_src).unwrap();
    let module_prefix: String = ordered
        .iter()
        .map(|m| std::fs::read_to_string(functional_dir.join(format!("{m}.cinch"))).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(
        functional_dir.join("bundle.source"),
        format!("{module_prefix}\n{consumer_src}"),
    )
    .unwrap();

    let fixture_c = functional_dir.join("fixture.c");
    let fixture_o = functional_dir.join("fixture.o");
    let foreign_fixture = prepare_palette_fixture_c(&vectors_path, &fixture_c);
    corpus_runner::run_cmd(
        &[
            corpus_runner::clang_bin(),
            "-O2".into(),
            "-fno-vectorize".into(),
            "-fno-slp-vectorize".into(),
            "-c".into(),
            fixture_c.to_string_lossy().into_owned(),
            "-o".into(),
            fixture_o.to_string_lossy().into_owned(),
        ],
        &functional_dir,
        &[],
    );

    let prepared = match &frontend {
        corpus_frontend::Frontend::Rust(rt) => {
            let init_dir = work.path().join("runtime-initialization");
            std::fs::create_dir_all(&init_dir).unwrap();
            corpus_runner::PreparedFrontend::prepare_rust(
                std::path::PathBuf::from(env!("CARGO_BIN_EXE_cinch")),
                rt,
                &init_dir,
            )
        }
        corpus_frontend::Frontend::Native(dir) => {
            corpus_runner::PreparedFrontend::prepare_native(dir, false)
        }
    };

    if matches!(frontend, corpus_frontend::Frontend::Rust(_)) {
        corpus_runner::run_cmd(
            &[
                prepared.compiler.to_string_lossy().into_owned(),
                "check".into(),
                functional_dir
                    .join("Main.cinch")
                    .to_string_lossy()
                    .into_owned(),
            ],
            &functional_dir,
            &[],
        );
    }

    let ir = functional_dir.join("consumer.ll");
    let exe = functional_dir.join("consumer");
    let emit_cmd = prepared.emit_ir_command(
        &functional_dir.join("Main.cinch"),
        &functional_dir.join("bundle.source"),
        &ir,
        false,
        matches!(frontend, corpus_frontend::Frontend::Native(_)),
    );
    corpus_runner::run_cmd(&emit_cmd, &functional_dir, &[]);
    let ir_text = std::fs::read_to_string(&ir).unwrap();
    let triple = corpus_runner::extract_target_triple(&ir_text)
        .or_else(|| prepared.provider_target.clone())
        .expect("missing emitted target triple");
    let mut link = vec![
        corpus_runner::clang_bin(),
        "-O2".into(),
        format!("--target={triple}"),
        ir.to_string_lossy().into_owned(),
        fixture_o.to_string_lossy().into_owned(),
    ];
    if let Some(provider) = &prepared.provider {
        link.push(provider.to_string_lossy().into_owned());
    }
    link.extend([
        prepared.runtime.to_string_lossy().into_owned(),
        "-ldl".into(),
        "-lpthread".into(),
        "-lm".into(),
        "-o".into(),
        exe.to_string_lossy().into_owned(),
    ]);
    corpus_runner::run_cmd(&link, &functional_dir, &[]);
    let profiles = corpus_runner::run_normal_and_poison_profiles(&exe, &functional_dir);

    let mut functional_report = json!({
        "status": "passed",
        "compiler_host_stack_bytes": corpus_runner::COMPILER_HOST_STACK_BYTES,
        "runtime_sha256": prepared.identity["runtime_sha256"],
        "foreign_fixture": foreign_fixture,
        "frontends": { prepared.label: prepared.identity },
        "runs": [{
            "frontend": prepared.label,
            "command": emit_cmd,
            "ir_sha256": corpus_runner::digest_file(&ir),
            "profiles": profiles,
        }],
        "profiles": profiles,
    });
    if matches!(frontend, corpus_frontend::Frontend::Native(_)) {
        let palette_doc = corpus_runner::read_interface_document(
            &functional_dir.join("consumer.ll.Image.Color.Palette.cinchif"),
            &functional_dir.join("consumer.ll.cpk"),
            "Image.Color.Palette",
        );
        let palette_hash = {
            use sha2::{Digest, Sha256};
            format!("{:x}", Sha256::digest(corpus_runner::cpk::canonical(&palette_doc).as_bytes()))
        };
        functional_report["defining_interfaces"] = json!({
            "Image.Color.Palette": palette_hash,
        });
    }
    let report = match &frontend {
        corpus_frontend::Frontend::Rust(_) => json!({
            "status": "passed",
            "runtime_initialization": prepared.runtime_init.unwrap(),
            "functional": functional_report,
        }),
        corpus_frontend::Frontend::Native(_) => functional_report,
    };

    assert_eq!(report["status"], "passed");
    let functional = match frontend {
        corpus_frontend::Frontend::Rust(_) => {
            let initialized = &report["runtime_initialization"];
            assert_eq!(initialized["archive_path"].as_str(), runtime.to_str());
            assert_eq!(initialized["archive_sha256"], initialized["snapshot_sha256"]);
            assert_eq!(report["functional"]["runtime_sha256"], initialized["archive_sha256"]);
            &report["functional"]
        }
        corpus_frontend::Frontend::Native(_) => {
            frontend.check_identity(&report);
            assert!(report["defining_interfaces"]["Image.Color.Palette"].is_string());
            &report
        }
    };
    assert_eq!(functional["status"], "passed");
    assert_eq!(functional["compiler_host_stack_bytes"], 64 * 1024 * 1024);
    assert_eq!(functional["foreign_fixture"]["exact_table_entries"], 472);
    assert_eq!(functional["foreign_fixture"]["palette_use_queries"], 1024);
    let profiles = functional["profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 2);
    for (profile, (poison, heap)) in profiles.iter().zip([("0", "32M"), ("1", "256M")]) {
        assert_eq!(profile["poison"], poison);
        assert_eq!(profile["heap"], heap);
        assert_eq!(profile["stack"], "8M");
        assert!(profile["stderr"].as_str().unwrap().contains("leaked=0"));
    }
}
