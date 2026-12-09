//! Canonical color documentation and selected public compiler runtime regression.
#[path = "common/corpus_frontend.rs"]
mod corpus_frontend;
#[path = "common/corpus_runner.rs"]
mod corpus_runner;

fn prepare_color_fixture_c(vectors_path: &std::path::Path, output: &std::path::Path) -> serde_json::Value {
    use serde_json::{json, Value};
    let data: Value = serde_json::from_slice(&std::fs::read(vectors_path).unwrap()).unwrap();
    let kinds: std::collections::HashMap<&str, usize> = data["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .map(|(i, v)| (v.as_str().unwrap(), i))
        .collect();
    let padded = |arr: &Value| -> [u64; 4] {
        let mut out = [0u64; 4];
        for (i, v) in arr.as_array().unwrap().iter().enumerate() {
            let n = v.as_u64().unwrap();
            assert!(n <= 65535);
            out[i] = n;
        }
        out
    };
    let nums = |vals: &[u64]| -> String {
        format!(
            "{{{}}}",
            vals.iter().map(u64::to_string).collect::<Vec<_>>().join(",")
        )
    };
    let observation = |row: &Value| -> String {
        if row.is_null() {
            return "{-1,{0,0,0,0},{0,0,0,0}}".to_owned();
        }
        let k = kinds[row["kind"].as_str().unwrap()];
        format!(
            "{{{k},{},{}}}",
            nums(&padded(&row["channels"])),
            nums(&padded(&row["rgba"]))
        )
    };
    let specification = |row: &Value| -> String {
        let k = kinds[row["kind"].as_str().unwrap()];
        format!("{{{k},{}}}", nums(&padded(&row["channels"])))
    };

    let mut code = String::from(
        "/* Read-only independent color fixture tables; no expected conversion arithmetic. */\n\
         #include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n\n\
         typedef struct { int64_t kind; uint16_t fields[4]; uint16_t rgba[4]; } ColorObservation;\n\
         typedef struct { int64_t kind; uint16_t fields[4]; } ColorSpecification;\n\
         static const ColorObservation observations[][12] = {\n",
    );
    let vectors = data["vectors"].as_array().unwrap();
    for v in vectors {
        let conv = v["converted"].as_array().unwrap();
        assert_eq!(conv.len(), 11);
        let mut items = Vec::with_capacity(12);
        items.push(observation(&v["value"]));
        for c in conv {
            items.push(observation(c));
        }
        code.push_str(&format!(" {{{}}},\n", items.join(",")));
    }
    code.push_str("};\n");

    let extract_u64s = |v: &Value| -> Vec<u64> {
        v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect()
    };
    let rgb_conv = data["rgb_conversions"].as_array().unwrap();
    let cmyk_conv = data["cmyk_conversions"].as_array().unwrap();
    let helper_families: [Vec<Vec<u64>>; 4] = [
        rgb_conv
            .iter()
            .map(|r| {
                let mut v = extract_u64s(&r["input"]);
                v.extend(extract_u64s(&r["ycbcr"]));
                v.push(0);
                v
            })
            .collect(),
        rgb_conv
            .iter()
            .map(|r| {
                let mut v = extract_u64s(&r["input"]);
                v.extend(extract_u64s(&r["cmyk"]));
                v
            })
            .collect(),
        rgb_conv
            .iter()
            .map(|r| {
                let mut v = extract_u64s(&r["input"]);
                v.extend(extract_u64s(&r["from_ycbcr"]));
                v.push(0);
                v
            })
            .collect(),
        cmyk_conv
            .iter()
            .map(|r| {
                let mut v = extract_u64s(&r["input"]);
                v.extend(extract_u64s(&r["rgb"]));
                v
            })
            .collect(),
    ];
    for (idx, rows) in helper_families.iter().enumerate() {
        code.push_str(&format!("static const int64_t helper{idx}[][7] = {{\n"));
        let lines: Vec<String> = rows.iter().map(|r| format!(" {}", nums(r))).collect();
        code.push_str(&lines.join(",\n"));
        code.push_str("\n};\n");
    }

    let palettes = data["palettes"].as_array().unwrap();
    let p_sizes: Vec<u64> = palettes
        .iter()
        .map(|r| r["colors"].as_array().unwrap().len() as u64)
        .collect();
    let p_indices: Vec<u64> = palettes.iter().map(|r| r["index"].as_u64().unwrap()).collect();
    code.push_str(&format!(
        "static const int64_t palette_sizes[] = {};\n",
        nums(&p_sizes)
    ));
    code.push_str(&format!(
        "static const int64_t palette_indices[] = {};\n",
        nums(&p_indices)
    ));
    let p_queries: Vec<String> = palettes.iter().map(|r| specification(&r["query"])).collect();
    code.push_str(&format!(
        "static const ColorSpecification palette_queries[] = {{\n{}\n}};\n",
        p_queries.join(",\n")
    ));
    let maximum = p_sizes.iter().copied().max().unwrap_or(1).max(1);
    code.push_str(&format!(
        "static const ColorSpecification palette_colors[][{maximum}] = {{\n"
    ));
    for row in palettes {
        let colors: Vec<String> = row["colors"]
            .as_array()
            .unwrap()
            .iter()
            .map(specification)
            .collect();
        let body = if colors.is_empty() {
            "{0,{0,0,0,0}}".to_owned()
        } else {
            colors.join(",")
        };
        code.push_str(&format!("{{{body}}},\n"));
    }
    code.push_str("};\nstatic const ColorObservation palette_results[] = {\n");
    let p_res: Vec<String> = palettes
        .iter()
        .map(|r| observation(&r["converted"]))
        .collect();
    code.push_str(&p_res.join(",\n"));
    code.push_str("\n};\nstatic const ColorObservation constants[] = {\n");
    let consts: Vec<String> = data["constants"]
        .as_array()
        .unwrap()
        .iter()
        .map(observation)
        .collect();
    code.push_str(&consts.join(",\n"));
    code.push_str(&format!(
        "\n}};\n\
         static int64_t checked(int64_t index, int64_t size) {{ if(index<0 || index>=size) abort(); return index; }}\n\
         int64_t color_fixture_total(int32_t unused) {{ (void)unused; return {nv}; }}\n\
         int64_t color_fixture_kind(int64_t i,int64_t model) {{ return observations[checked(i,{nv})][checked(model+1,12)].kind; }}\n\
         int64_t color_fixture_field(int64_t i,int64_t model,int64_t lane) {{ return observations[checked(i,{nv})][checked(model+1,12)].fields[checked(lane,4)]; }}\n\
         int64_t color_fixture_rgba(int64_t i,int64_t model,int64_t lane) {{ return observations[checked(i,{nv})][checked(model+1,12)].rgba[checked(lane,4)]; }}\n\
         int64_t color_fixture_helper_count(int64_t family) {{ switch(family) {{\n\
         case 0: return {h0}; case 1: return {h1}; case 2: return {h2}; case 3: return {h3}; default: abort(); }} }}\n\
         int64_t color_fixture_helpers(int64_t family,int64_t row,int64_t lane) {{ checked(lane,7); switch(family) {{\n\
         case 0: return helper0[checked(row,{h0})][lane];\n\
         case 1: return helper1[checked(row,{h1})][lane];\n\
         case 2: return helper2[checked(row,{h2})][lane];\n\
         case 3: return helper3[checked(row,{h3})][lane];\n\
         default: abort(); }} }}\n\
         int64_t color_fixture_palette_count(int32_t unused) {{ (void)unused; return {np}; }}\n\
         int64_t color_fixture_palette_size(int64_t i) {{ return palette_sizes[checked(i,{np})]; }}\n\
         static const ColorSpecification *palette_spec(int64_t i,int64_t slot) {{ checked(i,{np}); return slot == -1 ? &palette_queries[i] : &palette_colors[i][checked(slot,palette_sizes[i])]; }}\n\
         int64_t color_fixture_palette_kind(int64_t i,int64_t slot) {{ return palette_spec(i,slot)->kind; }}\n\
         int64_t color_fixture_palette_field(int64_t i,int64_t slot,int64_t lane) {{ return palette_spec(i,slot)->fields[checked(lane,4)]; }}\n\
         int64_t color_fixture_palette_index(int64_t i) {{ return palette_indices[checked(i,{np})]; }}\n\
         int64_t color_fixture_palette_result(int64_t i,int64_t field) {{\n\
          const ColorObservation *value=&palette_results[checked(i,{np})]; checked(field,9);\n\
          if(field==0) return value->kind; if(field<5) return value->fields[field-1]; return value->rgba[field-5]; }}\n\
         int64_t color_fixture_constant(int64_t i,int64_t field) {{\n\
          const ColorObservation *value=&constants[checked(i,4)]; checked(field,9);\n\
          if(field==0) return value->kind; if(field<5) return value->fields[field-1]; return value->rgba[field-5]; }}\n\
         int32_t color_fixture_failure(int64_t family,int64_t row,int64_t model) {{\n\
          fprintf(stderr,\"color-fixture: family=%lld row=%lld model=%lld\\n\",(long long)family,(long long)row,(long long)model); return 0; }}\n",
        nv = vectors.len(),
        h0 = helper_families[0].len(),
        h1 = helper_families[1].len(),
        h2 = helper_families[2].len(),
        h3 = helper_families[3].len(),
        np = palettes.len(),
    ));
    std::fs::write(output, code).unwrap();
    json!({
        "source_colors": vectors.len(),
        "observations_per_source": 12,
        "palettes": palettes.len(),
    })
}

/// Keep generated sources, original defining interfaces and diagnostics on any assertion failure.
struct ColorProject {
    /// The complete temporary project remains owned until success or explicit panic retention.
    directory: Option<tempfile::TempDir>,
}

impl ColorProject {
    /// Create one independent current-compiler project without using a frozen producer cache.
    fn new() -> Self {
        Self {
            directory: Some(
                tempfile::Builder::new()
                    .prefix("cinch-color-")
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

impl Drop for ColorProject {
    /// Retain all failed project bytes; clean only fully successful test output.
    fn drop(&mut self) {
        if std::thread::panicking() {
            let path = self.directory.take().unwrap().keep();
            eprintln!("retained failed color project: {}", path.display());
        }
    }
}

/// Every public/private color, model, palette, constructor and kernel has canonical prose.
#[test]
fn image_color_declarations_have_canonical_documentation() {
    let source = include_str!("../prelude/image/color.cinch");
    let parsed =
        cinch::cinchdoc::parse_source(source, Some("Image.Color"), "Image.Color", None, false)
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

/// Execute all committed model/helper/palette observations and actual retained callbacks with both heaps.
#[test]
fn rust_cli_executes_image_color_with_normal_and_poison_profiles() {
    use serde_json::json;
    use std::path::Path;

    let compiler_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repository = compiler_root.parent().unwrap();
    let work = ColorProject::new();
    let runtime = compiler_root.join("runtime/target/release/libcinchruntime.a");
    let frontend = corpus_frontend::Frontend::selected(&runtime);

    let functional_dir = work.path().join("functional");
    std::fs::create_dir_all(&functional_dir).unwrap();
    let color_src = include_str!("../prelude/image/color.cinch");
    let consumer_src =
        std::fs::read_to_string(repository.join("experiments/image-color-v1/consumer.cinch"))
            .unwrap();
    let vectors_path = repository.join("experiments/image-color-v1/vectors.json");
    std::fs::write(functional_dir.join("Image.Color.cinch"), color_src).unwrap();
    std::fs::write(functional_dir.join("Main.cinch"), &consumer_src).unwrap();
    std::fs::write(
        functional_dir.join("bundle.source"),
        format!("{color_src}\n{consumer_src}"),
    )
    .unwrap();

    let fixture_c = functional_dir.join("fixture.c");
    let fixture_o = functional_dir.join("fixture.o");
    let foreign_fixture = prepare_color_fixture_c(&vectors_path, &fixture_c);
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
                functional_dir.join("Main.cinch").to_string_lossy().into_owned(),
            ],
            &functional_dir,
            &[],
        );
    }

    let run_row = prepared.compile_link_and_run_case(
        &functional_dir,
        "color",
        &[&fixture_o],
        2,
        false,
    );
    let functional_report = json!({
        "status": "passed",
        "compiler_host_stack_bytes": corpus_runner::COMPILER_HOST_STACK_BYTES,
        "runtime_sha256": prepared.identity["runtime_sha256"],
        "foreign_fixture": foreign_fixture,
        "frontends": { prepared.label: prepared.identity },
        "runs": [run_row.clone()],
        "profiles": run_row["profiles"],
    });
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
            assert_eq!(
                initialized["archive_sha256"],
                initialized["snapshot_sha256"]
            );
            assert_eq!(
                report["functional"]["runtime_sha256"],
                initialized["archive_sha256"]
            );
            &report["functional"]
        }
        corpus_frontend::Frontend::Native(_) => {
            frontend.check_identity(&report);
            &report
        }
    };
    assert_eq!(functional["status"], "passed");
    assert_eq!(functional["compiler_host_stack_bytes"], 64 * 1024 * 1024);
    assert_eq!(functional["foreign_fixture"]["source_colors"], 1808);
    assert_eq!(functional["foreign_fixture"]["observations_per_source"], 12);
    let profiles = functional["profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 2);
    for (profile, (poison, heap)) in profiles.iter().zip([("0", "32M"), ("1", "256M")]) {
        assert_eq!(profile["poison"], poison);
        assert_eq!(profile["heap"], heap);
        assert_eq!(profile["stack"], "8M");
        assert!(profile["stderr"].as_str().unwrap().contains("leaked=0"));
    }
}
