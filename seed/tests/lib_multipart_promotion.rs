//! SDK-free gates for the isolated Region-carrier and both-effect candidate.
#[path = "common/corpus_frontend.rs"]
mod corpus_frontend;
#[path = "common/corpus_runner.rs"]
mod corpus_runner;

fn promo_expected_sink() -> (u64, u64, usize) {
    let word = |mut h: u64, n: u64| -> u64 {
        for b in n.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(1099511628211);
        }
        h
    };
    let header: &[u8] = b"--outer\r\nContent-Disposition: form-data; name=\"f\"\r\n\r\n";
    let mut trace: u64 = 14695981039346656037;
    let mut output: u64 = 14695981039346656037;
    let mut size = 0usize;
    for (offer, count, error) in [
        (header, header.len(), 0u64),
        (b"abcd".as_slice(), 2, 1),
        (b"xyz".as_slice(), 1, 0),
        (b"".as_slice(), 0, 4),
    ] {
        trace = word(trace, offer.len() as u64);
        for &b in offer {
            trace = (trace ^ u64::from(b)).wrapping_mul(1099511628211);
        }
        trace = word(word(trace, count as u64), error);
        for &b in &offer[..count] {
            output = (output ^ u64::from(b)).wrapping_mul(1099511628211);
        }
        size += count;
    }
    (trace, output, size)
}

fn promo_inspect_contracts(
    interface: &serde_json::Value,
    changes: &[serde_json::Value],
    source: &str,
    public: bool,
) -> Vec<serde_json::Value> {
    use serde_json::{json, Value};
    let mut nominals: std::collections::HashMap<String, Value> = std::collections::HashMap::new();
    for val in interface["exports"]["values"].as_array().unwrap() {
        if let Some(noms) = val
            .get("resolved")
            .and_then(|r| r.get("nominals"))
            .and_then(|n| n.as_array())
        {
            for nom in noms {
                let id = nom["identity"].as_str().unwrap().to_owned();
                if let Some(prev) = nominals.get(&id) {
                    assert_eq!(prev, nom, "contradictory defining contracts: {id}");
                } else {
                    nominals.insert(id, nom.clone());
                }
            }
        }
    }
    let exported: std::collections::HashMap<&str, &Value> = interface["exports"]["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["name"].as_str().unwrap(), row))
        .collect();
    let ctor_re = regex::Regex::new(r"(?m)^    (\w+)\s*::").unwrap();
    let mut result = Vec::new();
    for change in changes {
        if (change["visibility"].as_str() == Some("public")) != public {
            continue;
        }
        let name = change["name"].as_str().unwrap();
        let identity = format!("Effect.Multipart.{name}");
        let nominal = &nominals[&identity];
        let parameters = nominal["parameters"].as_array().unwrap();
        assert!(!parameters.is_empty());
        assert_eq!(parameters[0]["name"].as_str(), Some("r"));
        assert_eq!(parameters[0]["kind"].as_str(), Some("Region"));
        for row in &parameters[1..] {
            assert_eq!(row["kind"].as_str(), Some("Type"));
        }
        let header_pat = format!(
            r"(?m)^  {}\n((?:    .*\n|\n)+)",
            regex::escape(change["proposal_header"].as_str().unwrap())
        );
        let block_re = regex::Regex::new(&header_pat).unwrap();
        let block = block_re
            .captures(source)
            .unwrap_or_else(|| panic!("missing exact declaration: {name}"));
        let constructors: Vec<Value> = ctor_re
            .captures_iter(&block[1])
            .map(|c| Value::String(format!("Effect.Multipart.{}", &c[1])))
            .collect();
        assert!(!constructors.is_empty());
        assert_eq!(nominal["constructors"].as_array().unwrap(), &constructors);
        if public {
            assert_eq!(exported[name]["parameters"].as_array().unwrap(), parameters);
        }
        result.push(json!({
            "identity": identity,
            "visibility": change["visibility"],
            "parameters": parameters,
            "constructors": nominal["constructors"],
        }));
    }
    result
}

fn promo_observation_source(source: &str, changes: &[serde_json::Value]) -> String {
    let mut observed = source.to_owned();
    let prefix_re = regex::Regex::new(r"^data \w+ \(r :: Region\)").unwrap();
    for change in changes {
        if change["visibility"].as_str() != Some("private") {
            continue;
        }
        let name = change["name"].as_str().unwrap();
        let mut kebab = String::new();
        for (i, ch) in name.chars().enumerate() {
            if i > 0 && ch.is_ascii_uppercase() {
                kebab.push('-');
            }
            kebab.push(ch.to_ascii_lowercase());
        }
        let witness = format!("observe-{kebab}");
        let header = change["proposal_header"].as_str().unwrap();
        let stripped = prefix_re.replace(header, "");
        let parameters = stripped.strip_suffix(" where").unwrap_or(&stripped).trim();
        let target = if parameters.is_empty() {
            format!("{name} r")
        } else {
            format!("{name} r {parameters}")
        };
        observed.push_str(&format!(
            "\n  export {witness}\n\n\
             \x20 -- | Observe the defining private carrier kind without adding an operation.\n\
             \x20 {witness} :: forall (r :: Region) {parameters}. {target} -> {target}\n\
             \x20 {witness} value = value\n"
        ));
    }
    observed
}

fn promo_build_fixture_objects(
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
    let export_re = regex::Regex::new(r"(?m)^(\s*export\s+)").unwrap();
    let uses_wide = mp_src.contains("equal-sixteen-mask ::");
    if uses_wide {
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
    } else {
        assert!(mp_src.contains("prim equal-sixteen ::"));
        let mp_src = export_re
            .replace(&mp_src, "${1}equal-sixteen, ")
            .into_owned();
        std::fs::write(&mp_path, mp_src).unwrap();
        std::fs::write(
            probe.join("Main.cinch"),
            r#"-- | Root Text.Multipart equal-sixteen kernel for foreign-object oracle verification.
module Main where
  import Data.Bytes
  import Data.Bytes.Word
  import Data.Machine
  import Text.Multipart
  -- | Non-inlinable wrapper around Text.Multipart.equal-sixteen.
  #[noinline]
  probe-equal :: U64 -> U64 -> U8 -> I64 -> U32
  probe-equal lo hi m k = if lt-i64 k 0 then probe-equal lo hi m (wrapping-add-i64 k 1) else equal-sixteen lo hi m
  -- | Keep equal-sixteen reachable in emitted LLVM IR.
  main :: Int
  main =
    let b = bytes-new 16 in
    int-from-i64 (u32-to-i64 (probe-equal (bytes-read-le64 b 0) (bytes-read-le64 b 8) (bytes-get-u8-at b 0) 0))
"#,
        )
        .unwrap();
    }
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
    let eq_ret_conv = if eq_ret == "i64" {
        "  %r32 = trunc i64 %r to i32\n  ret i32 %r32\n"
    } else {
        "  ret i32 %r\n"
    };
    if uses_wide {
        let eq_m = if eq_params[1] == "i64" { "  %m = zext i8 %2 to i64\n" } else { "" };
        let eq_m_arg = if eq_params[1] == "i64" { "i64 %m" } else { "i8 %2" };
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
    } else {
        let eq_m = if eq_params[2] == "i64" { "  %m = zext i8 %2 to i64\n" } else { "" };
        let eq_m_arg = if eq_params[2] == "i64" { "i64 %m" } else { "i8 %2" };
        ir.push_str(&format!(
            "\ndefine i32 @multipart_equal16(i64 %0, i64 %1, i8 %2) {{\n\
             {eq_m}\
               %r = call {eq_ret} @\"{eq_sym}\"(i64 %0, i64 %1, {eq_m_arg}, i64 0)\n\
             {eq_ret_conv}\
             }}\n"
        ));
    }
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

/// Keep the complete generated project plain when a qualification assertion fails.
struct QualificationDirectory(Option<tempfile::TempDir>);

impl QualificationDirectory {
    /// Locate the owned project without transferring cleanup responsibility.
    fn path(&self) -> &std::path::Path {
        self.0.as_ref().unwrap().path()
    }
}

impl Drop for QualificationDirectory {
    /// Preserve sources, interfaces, diagnostics and generated artifacts during unwinding.
    fn drop(&mut self) {
        if std::thread::panicking() {
            if let Some(directory) = self.0.take() {
                eprintln!(
                    "retained failed multipart qualification: {}",
                    directory.keep().display()
                );
            }
        }
    }
}

/// The review candidate keeps canonical documentation on every declaration.
#[test]
fn isolated_multipart_candidate_has_canonical_documentation() {
    for (module, source) in [
        (
            "Effect.Multipart",
            include_str!("../../experiments/multipart-promotion-v1/sources/Effect.Multipart.cinch"),
        ),
        (
            "Text.Multipart",
            include_str!("../../experiments/multipart-promotion-v1/sources/Text.Multipart.cinch"),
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
                .unwrap_or_else(|| panic!("missing documentation: {}", declaration.id));
            assert!(!doc.legacy, "{}", declaration.id);
            let text = doc.markdown.to_lowercase();
            assert!(!text.contains("golang") && !text.contains("go's") && !text.contains("go "));
        }
    }
}

/// The selected compiler checks genuine kinds and executes live Part/File/sink
/// callbacks, retained aliases, short writes and prefix errors under both heaps.
#[test]
fn selected_compiler_executes_isolated_multipart_factories_with_region_metadata() {
    use serde_json::{json, Value};
    use std::collections::BTreeMap;

    let compiler_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let repository = compiler_root.parent().unwrap();
    let runtime = compiler_root.join("runtime/target/release/libcinchruntime.a");
    let work = QualificationDirectory(Some(tempfile::tempdir().unwrap()));
    let frontend = corpus_frontend::Frontend::selected(&runtime);

    let candidate = repository.join("experiments/multipart-promotion-v1");
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(candidate.join("manifest.json")).unwrap()).unwrap();
    let effect_path = candidate.join("sources/Effect.Multipart.cinch");
    let text_path = candidate.join("sources/Text.Multipart.cinch");
    assert_eq!(
        corpus_runner::digest_file(&effect_path),
        manifest["sources"]["Effect.Multipart.cinch"].as_str().unwrap()
    );
    assert_eq!(
        corpus_runner::digest_file(&text_path),
        manifest["sources"]["Text.Multipart.cinch"].as_str().unwrap()
    );

    let project = work.path().join("source");
    let observation = work.path().join("metadata");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&observation).unwrap();

    let mut consumer = std::fs::read_to_string(repository.join("tooling/data/multipart-consumer.cinchpart"))
        .unwrap()
        .replacen(
            "  import Data.Bytes\n",
            "  import Data.Bytes\n  import Data.Mutable.Var\n",
            1,
        );
    for part in [
        "multipart-storage",
        "multipart-managed-storage",
        "multipart-live-effects",
    ] {
        consumer.push_str(
            &std::fs::read_to_string(repository.join(format!("tooling/data/{part}.cinchpart")))
                .unwrap(),
        );
    }
    let (trace, output_hash, size) = promo_expected_sink();
    consumer.push_str(&format!(
        "\n  -- | Execute all three live factories and real independent kernel/resource observations.\n\
         \x20 main :: Unit ->{{IO r, Mut r}} Int\n\
         \x20 main unit = with (io = newIO ()) in\n\
         \x20   let kernels = raw-kernels 0 in\n\
         \x20   let part = live-part-control () in\n\
         \x20   let sink = live-sink-control {trace} {output_hash} {size} in\n\
         \x20   let file = live-file-control () in\n\
         \x20   if eq-i32 kernels 0 then (if part then (if sink then (if file then 0 else 3) else 2) else 1) else 250\n"
    ));

    let mut overrides = BTreeMap::new();
    overrides.insert("Text.Multipart".to_owned(), text_path);
    overrides.insert("Effect.Multipart".to_owned(), effect_path.clone());
    let (closure, ordered) = corpus_runner::source_closure(repository, &consumer, &overrides);
    for (name, path) in &closure {
        std::fs::copy(path, project.join(format!("{name}.cinch"))).unwrap();
    }
    std::fs::write(project.join("Main.cinch"), &consumer).unwrap();
    let module_prefix: String = ordered
        .iter()
        .map(|m| std::fs::read_to_string(project.join(format!("{m}.cinch"))).unwrap())
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(
        project.join("bundle.source"),
        format!("{module_prefix}\n{consumer}"),
    )
    .unwrap();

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

    let effect_src = std::fs::read_to_string(&effect_path).unwrap();
    let changes = manifest["changes"].as_array().unwrap();
    let observed_effect = promo_observation_source(&effect_src, changes);
    let (fixture_o, kernels_o) = promo_build_fixture_objects(repository, &project);

    let (public_doc, private_doc, ir_path, emit_cmd) = match &frontend {
        corpus_frontend::Frontend::Rust(_) => {
            corpus_runner::run_cmd(
                &[
                    prepared.compiler.to_string_lossy().into_owned(),
                    "check".into(),
                    project.join("Main.cinch").to_string_lossy().into_owned(),
                ],
                &project,
                &[],
            );
            let public_doc = corpus_runner::read_interface_document(
                &project.join("build/Effect.Multipart.cinchif"),
                &project.join("build/Main.cpk"),
                "Effect.Multipart",
            );
            for name in &ordered {
                std::fs::copy(
                    project.join(format!("{name}.cinch")),
                    observation.join(format!("{name}.cinch")),
                )
                .unwrap();
            }
            std::fs::write(observation.join("Effect.Multipart.cinch"), &observed_effect).unwrap();
            std::fs::write(
                observation.join("Main.cinch"),
                "-- | Inspect a source-checked carrier observation copy without execution.\n\
                 module Main where\n  import Effect.Multipart\n  main :: Int\n  main = 0\n",
            )
            .unwrap();
            corpus_runner::run_cmd(
                &[
                    prepared.compiler.to_string_lossy().into_owned(),
                    "check".into(),
                    observation.join("Main.cinch").to_string_lossy().into_owned(),
                ],
                &observation,
                &[],
            );
            let private_doc = corpus_runner::read_interface_document(
                &observation.join("build/Effect.Multipart.cinchif"),
                &observation.join("build/Main.cpk"),
                "Effect.Multipart",
            );
            let ir = project.join("rust-live-effects.ll");
            let cmd = prepared.emit_ir_command(
                &project.join("Main.cinch"),
                &project.join("bundle.source"),
                &ir,
                false,
                false,
            );
            corpus_runner::run_cmd(&cmd, &project, &[]);
            (public_doc, private_doc, ir, cmd)
        }
        corpus_frontend::Frontend::Native(snap) => {
            let ir = project.join("consumer.ll");
            let cmd = prepared.emit_ir_command(
                &project.join("Main.cinch"),
                &project.join("bundle.source"),
                &ir,
                false,
                true,
            );
            corpus_runner::run_cmd(&cmd, &project, &[]);
            let public_doc = corpus_runner::read_interface_document(
                &project.join("consumer.ll.Effect.Multipart.cinchif"),
                &project.join("consumer.ll.cpk"),
                "Effect.Multipart",
            );
            let obs_modules: Vec<String> = ordered
                .iter()
                .map(|m| {
                    if m == "Effect.Multipart" {
                        observed_effect.clone()
                    } else {
                        std::fs::read_to_string(project.join(format!("{m}.cinch"))).unwrap()
                    }
                })
                .collect();
            let check_path = observation.join("Main.cinch");
            std::fs::write(
                &check_path,
                format!(
                    "{}\nmodule Main where\n  import Effect.Multipart\n  main :: Int\n  main = 0\n",
                    obs_modules.join("\n")
                ),
            )
            .unwrap();
            let checked_out = observation.join("checked");
            corpus_runner::run_cmd(
                &[
                    prepared.compiler.to_string_lossy().into_owned(),
                    "--check".into(),
                    "--interfaces".into(),
                    snap.join("base.cpk").to_string_lossy().into_owned(),
                    check_path.to_string_lossy().into_owned(),
                    checked_out.to_string_lossy().into_owned(),
                ],
                &observation,
                &[],
            );
            let private_doc = corpus_runner::read_interface_document(
                &observation.join("build/Effect.Multipart.cinchif"),
                &observation.join("checked.cpk"),
                "Effect.Multipart",
            );
            (public_doc, private_doc, ir, cmd)
        }
    };

    let public_contracts = promo_inspect_contracts(&public_doc, changes, &effect_src, true);
    let private_contracts = promo_inspect_contracts(&private_doc, changes, &effect_src, false);

    let ir_text = std::fs::read_to_string(&ir_path).unwrap();
    let triple = corpus_runner::extract_target_triple(&ir_text)
        .or_else(|| prepared.provider_target.clone())
        .expect("missing emitted target triple");
    let exe = project.join("consumer");
    let mut link = vec![
        corpus_runner::clang_bin(),
        "-O2".into(),
        format!("--target={triple}"),
        ir_path.to_string_lossy().into_owned(),
        fixture_o.to_string_lossy().into_owned(),
        kernels_o.to_string_lossy().into_owned(),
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
    corpus_runner::run_cmd(&link, &project, &[]);
    let profiles = corpus_runner::run_normal_and_poison_profiles(&exe, &project);

    let run_row = json!({
        "frontend": prepared.label,
        "command": emit_cmd,
        "ir_sha256": corpus_runner::digest_file(&ir_path),
        "profiles": profiles,
    });
    let metadata = json!({
        "public_contracts": public_contracts,
        "private_contracts": private_contracts,
    });
    let mut report = json!({
        "compiler_host_stack_bytes": corpus_runner::COMPILER_HOST_STACK_BYTES,
        "compiler_sha256": prepared.identity["compiler_sha256"],
        "runtime_sha256": prepared.identity["runtime_sha256"],
        "frontends": { prepared.label: prepared.identity },
        "phases": ["source", "metadata", "live-runtime"],
        "runs": [run_row],
    });
    if let Some(init) = prepared.runtime_init {
        report["runtime_initialization"] = init;
    }

    assert_eq!(report["compiler_host_stack_bytes"], 64 * 1024 * 1024);
    let live = match frontend {
        corpus_frontend::Frontend::Rust(_) => {
            assert_eq!(
                report["runtime_initialization"]["archive_path"].as_str(),
                runtime.to_str()
            );
            assert_eq!(
                report["runtime_initialization"]["archive_sha256"],
                report["runtime_sha256"]
            );
            assert_eq!(
                report["runtime_initialization"]["snapshot_sha256"],
                report["runtime_sha256"]
            );
            report.clone()
        }
        corpus_frontend::Frontend::Native(_) => {
            frontend.check_identity(&report);
            report.clone()
        }
    };
    assert_eq!(report["phases"].as_array().unwrap().len(), 3);
    for (key, count) in [("public_contracts", 12), ("private_contracts", 7)] {
        let contracts = metadata[key].as_array().unwrap();
        assert_eq!(contracts.len(), count);
        for contract in contracts {
            assert_eq!(contract["parameters"][0]["kind"], "Region");
            assert!(!contract["constructors"].as_array().unwrap().is_empty());
        }
    }
    assert_eq!(live["runtime_sha256"], report["runtime_sha256"]);
    assert_eq!(live["compiler_sha256"], report["compiler_sha256"]);
    assert_eq!(live["runs"].as_array().unwrap().len(), 1);
    let profiles = live["runs"][0]["profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 2);
    for (profile, (poison, heap)) in profiles.iter().zip([("0", "32M"), ("1", "256M")]) {
        assert_eq!(profile["poison"], poison);
        assert_eq!(profile["heap"], heap);
        assert_eq!(profile["stack"], "8M");
        assert!(profile["stderr"].as_str().unwrap().contains("leaked=0"));
    }
}
