//! Port of tooling/tests/test_bootstrap.py, test_bootstrap_interfaces.py,
//! and test_bootstrap_objects.py, plus pure-std JSON & SHA-256 vector tests.
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use cinch_bootstrap::bootstrap::{
    self, bundle, cached, failure_evidence, pgo_base_interfaces, record_build, runtime_abi_source,
    source_hash, validate_heap_limit, write_json, BootstrapContext, ProviderInfo, COMPILER_PRELUDE,
    RUNTIME_ABIS,
};
use cinch_bootstrap::bootstrap_interfaces::{
    self as contracts, interface_hash, read_contract, validate_contract, verify_dependencies,
};
use cinch_bootstrap::bootstrap_objects::{
    self, admitted_interface_identities, requested_roots, source_snapshot, ENTRY,
};
use cinch_bootstrap::json::{self, Json};
use cinch_bootstrap::pack_interfaces::{pack, packed_manifest, PackedInterfaces};
use cinch_bootstrap::sha256;
use cinch_bootstrap::sys::{self, TempDir};
use cinch_bootstrap::tar;
use cinch_bootstrap::toml;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn checked_interface_fixture() -> Json {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/checked-interface.json");
    json::parse(&fs::read_to_string(p).unwrap()).unwrap()
}

fn ctx_in(root: PathBuf, build: PathBuf) -> BootstrapContext {
    let mut ctx = BootstrapContext::from_env();
    ctx.root = root;
    ctx.build = build;
    ctx
}

// ---------------------------------------------------------------- SHA-256 & JSON sanity

#[test]
fn test_sha256_nist_vectors() {
    assert_eq!(
        sha256::digest(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256::digest(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256::digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn test_json_roundtrip_and_duplicate_rejection() {
    let doc = checked_interface_fixture();
    let canon = doc.to_canonical();
    assert_eq!(json::parse_unique(&canon).unwrap(), doc);
    assert!(json::parse_unique(r#"{"a":1,"a":2}"#).is_err());
}

// ---------------------------------------------------------------- test_bootstrap.py

#[test]
fn test_failed_smoke_prints_diagnostics_before_build_tree_disappears() {
    let temp = TempDir::new("smoke-fail-").unwrap();
    let mut ctx = ctx_in(repo_root(), temp.path().to_path_buf());
    ctx.run_hook = Some(Arc::new(|_cmd, dir, log, _append, _env| {
        fs::write(log, "compiler failed\n").unwrap();
        fs::write(dir.join("program.ll.diagnostics"), "package read: unexpected EOF\n").unwrap();
        fs::write(dir.join("report.txt"), "frontend exit 7\n").unwrap();
        Ok(7)
    }));
    let err = ctx.smoke(1, Path::new("cinch")).unwrap_err();
    assert!(err.contains("exit 7"), "{err}");
    assert!(err.contains("unexpected EOF"), "{err}");
    assert!(err.contains("frontend exit 7"), "{err}");
}

#[test]
fn test_failure_evidence_is_bounded_and_tolerates_absent_files() {
    let temp = TempDir::new("evidence-").unwrap();
    let log = temp.path().join("build.log");
    let content = format!(
        "{}important error\n{}",
        "discarded line\n".repeat(100),
        "x".repeat(10000)
    );
    fs::write(&log, content).unwrap();
    let missing = temp.path().join("missing");
    let ev = failure_evidence(&[&log, &missing]);
    assert!(ev.contains("important error"));
    let lines: Vec<&str> = ev.lines().collect();
    assert_eq!(lines.len(), 81);
    assert!(lines.iter().map(|l| l.len()).max().unwrap() <= 2000);
}

#[test]
fn test_seed_pgo_packs_the_training_contracts() {
    let document = checked_interface_fixture();
    let temp = TempDir::new("seed-pgo-").unwrap();
    let stage = temp.path();
    let output = stage.join("sources/build");
    fs::create_dir_all(&output).unwrap();
    fs::write(output.join("training.cinchif"), contracts::canonical(&document)).unwrap();
    let mut excluded = document.as_object().unwrap().clone();
    excluded.insert("module".into(), Json::Str("InWorkload".into()));
    fs::write(
        output.join("excluded.cinchif"),
        contracts::canonical(&Json::Object(excluded)),
    )
    .unwrap();

    let defined: BTreeSet<String> = ["InWorkload".to_string()].into_iter().collect();
    let package = pgo_base_interfaces(stage, &defined).unwrap();
    assert_eq!(package, stage.join("pgo/interfaces.cpk"));
    let bytes = fs::read(&package).unwrap();
    let docs = PackedInterfaces::parse(&bytes).unwrap().documents().unwrap();
    assert_eq!(
        docs,
        vec![(
            document.get_str("module").unwrap().to_string(),
            interface_hash(&document).unwrap(),
            document,
        )]
    );
    let entries: Vec<PathBuf> = fs::read_dir(package.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(entries, vec![package]);
}

fn write_fake_clang(dir: &Path, name: &str) -> PathBuf {
    let script = dir.join(name);
    fs::write(
        &script,
        "#!/bin/sh\n\
         if [ \"$1\" = \"--version\" ]; then echo 'clang fake 1.0'; exit 0; fi\n\
         out=''\n\
         prev=''\n\
         for a in \"$@\"; do\n\
           if [ \"$prev\" = \"-o\" ]; then out=\"$a\"; fi\n\
           prev=\"$a\"\n\
         done\n\
         if [ -n \"$out\" ]; then printf 'stub' > \"$out\"; fi\n\
         exit 0\n",
    )
    .unwrap();
    sys::set_mode(&script, 0o755).unwrap();
    script
}

#[test]
fn test_seed_frontend_exits_before_checked_host_link() {
    let _guard = ENV_LOCK.lock().unwrap();
    let saved_clang = env::var_os("CINCH_CLANG");
    let temp = TempDir::new("seed-link-").unwrap();
    let root = temp.path();
    let fake_clang = write_fake_clang(root, "fake-clang.sh");
    env::set_var("CINCH_CLANG", &fake_clang);

    let sources = root.join("sources");
    fs::create_dir_all(sources.join("build")).unwrap();
    let runtime = root.join("target/release/libcinchruntime.a");
    fs::create_dir_all(runtime.parent().unwrap()).unwrap();
    let runner = root.join("seed");
    let compiler = root.join("cinch");
    let log = root.join("build.log");
    let manifest = sources.join("build/Main.manifest.json");
    let link_env = BTreeMap::new();

    let calls = Arc::new(Mutex::new(Vec::<(Vec<String>, bool, Option<BTreeMap<String, String>>)>::new()));
    let calls_c = Arc::clone(&calls);
    let runner_s = runner.to_string_lossy().into_owned();
    let manifest_c = manifest.clone();
    let ir_c = compiler.with_extension("ll");
    let mut ctx = ctx_in(repo_root(), root.to_path_buf());
    ctx.jobs = 1;
    ctx.run_hook = Some(Arc::new(move |cmd, _cwd, _log, append, env_extra| {
        calls_c.lock().unwrap().push((cmd.to_vec(), append, env_extra.cloned()));
        if cmd[0] == runner_s {
            fs::write(
                &ir_c,
                "target triple = \"x86_64-unknown-linux-gnu\"\ndefine i64 @main() {\n  ret i64 0\n}\n",
            )
            .unwrap();
            write_json(
                &manifest_c,
                &json::obj([(
                    "link",
                    json::obj([
                        ("words", Json::Array(vec![Json::Str("-lchecked".into())])),
                        ("native_objects", Json::Array(vec![])),
                        ("shared", Json::Bool(false)),
                    ]),
                )]),
            )
            .unwrap();
        }
        Ok(0)
    }));

    let code = ctx
        .compile_seed_stage(&runner, &sources, &compiler, &runtime, &log, &[], &link_env)
        .unwrap();
    assert_eq!(code, 0);
    let recorded = calls.lock().unwrap();
    assert_eq!(recorded.len(), 2);
    assert_eq!(
        recorded[0].0,
        vec![
            runner.to_string_lossy().into_owned(),
            "emit-ir".into(),
            sources.join("Main.cinch").to_string_lossy().into_owned(),
            "-o".into(),
            compiler.with_extension("ll").to_string_lossy().into_owned(),
        ]
    );
    assert_eq!(recorded[1].0[0], fake_clang.to_string_lossy().into_owned());
    assert!(recorded[1].0.contains(&runtime.to_string_lossy().into_owned()));
    assert!(recorded[1].0.contains(&"-o".to_string()));
    assert!(recorded[1].0.contains(&compiler.to_string_lossy().into_owned()));
    assert!(recorded[1].0.contains(&"-lchecked".to_string()));
    assert!(recorded[1].1);
    drop(recorded);

    // Failed emit-ir stops before link
    let fail_count = Arc::new(Mutex::new(0usize));
    let fc = Arc::clone(&fail_count);
    ctx.run_hook = Some(Arc::new(move |_cmd, _cwd, _log, _a, _e| {
        *fc.lock().unwrap() += 1;
        Ok(4)
    }));
    assert_eq!(
        ctx.compile_seed_stage(&runner, &sources, &compiler, &runtime, &log, &[], &link_env)
            .unwrap(),
        4
    );
    assert_eq!(*fail_count.lock().unwrap(), 1);

    // Custom flags invoke `build`
    let seen_custom = Arc::new(Mutex::new(Vec::<String>::new()));
    let sc = Arc::clone(&seen_custom);
    ctx.run_hook = Some(Arc::new(move |cmd, _cwd, _log, _a, _e| {
        *sc.lock().unwrap() = cmd.to_vec();
        Ok(0)
    }));
    ctx.compile_seed_stage(
        &runner,
        &sources,
        &compiler,
        &runtime,
        &log,
        &["--no-stack-alloc".into()],
        &link_env,
    )
    .unwrap();
    assert_eq!(seen_custom.lock().unwrap()[1], "build");
    assert!(seen_custom.lock().unwrap().contains(&"--no-stack-alloc".to_string()));

    if let Some(v) = saved_clang { env::set_var("CINCH_CLANG", v); } else { env::remove_var("CINCH_CLANG"); }
}

#[test]
fn test_identical_stage_ir_reuses_only_intact_shard_text() {
    let temp = TempDir::new("shard-reuse-").unwrap();
    let ctx = ctx_in(repo_root(), temp.path().to_path_buf());
    let first = temp.path().join("stage2");
    let second = temp.path().join("stage3");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    let ir = "define i32 @foo() {\n  ret i32 1\n}\n";
    fs::write(first.join("compiler.ll"), ir).unwrap();
    fs::write(second.join("compiler.ll"), ir).unwrap();

    let (_, paths) = ctx.prepare_link_ir(&first.join("compiler.ll"), 2).unwrap();
    let expected: Vec<Vec<u8>> = paths.iter().map(|p| fs::read(p).unwrap()).collect();
    let (_, paths2) = ctx.prepare_link_ir(&second.join("compiler.ll"), 2).unwrap();
    assert_eq!(paths2, paths);

    // Corrupt a shard -> regenerated
    fs::write(&paths[0], b"changed").unwrap();
    ctx.prepare_link_ir(&second.join("compiler.ll"), 2).unwrap();
    let repaired: Vec<Vec<u8>> = paths.iter().map(|p| fs::read(p).unwrap()).collect();
    assert_eq!(repaired, expected);

    // Change IR -> new shard path & content
    fs::write(second.join("compiler.ll"), ir.replace("ret i32 1", "ret i32 2")).unwrap();
    let (_, changed) = ctx.prepare_link_ir(&second.join("compiler.ll"), 2).unwrap();
    let changed_bytes: Vec<Vec<u8>> = changed.iter().map(|p| fs::read(p).unwrap()).collect();
    assert_ne!(changed_bytes, expected);
}

#[test]
fn test_compiler_snapshot_excludes_neighboring_reproduction_clients() {
    let original = repo_root();
    let temp = TempDir::new("snapshot-excl-").unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("compiler/pins")).unwrap();
    for entry in fs::read_dir(original.join("compiler")).unwrap() {
        let p = entry.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy();
        if name == "cinch" && p.is_dir() {
            copy_tree(&p, &root.join("compiler/cinch"));
        }
    }
    std::os::unix::fs::symlink(original.join("compiler/programs"), root.join("compiler/programs"))
        .unwrap();
    std::os::unix::fs::symlink(original.join("seed"), root.join("seed")).unwrap();
    fs::copy(
        original.join("compiler/pins/library-provider.lock.json"),
        root.join("compiler/pins/library-provider.lock.json"),
    )
    .unwrap();

    let ctx = ctx_in(root.to_path_buf(), temp.path().join("build"));
    let before = ctx.collect_compiler_sources(None).unwrap();
    fs::write(
        root.join("compiler/regression-client.cinch"),
        "module Main where\n  main :: Int\n  main = 0\n",
    )
    .unwrap();
    let after = ctx.collect_compiler_sources(None).unwrap();
    assert_eq!(before, after);
    assert!(!String::from_utf8_lossy(&after["Main.cinch"]).contains("regression-client"));
}

#[test]
fn test_seed_runtime_failure_cannot_fall_back_to_debug_archive() {
    let temp = TempDir::new("seed-rt-fail-").unwrap();
    let build = temp.path();
    let mut files = BTreeMap::new();
    files.insert("seed/runtime/src/lib.rs".into(), b"pinned runtime".to_vec());
    let lock = json::obj([
        ("revision", Json::Str("seed".into())),
        ("source_sha256", Json::Str(source_hash(&files))),
    ]);
    let snap_id = sha256::digest(lock.to_python_default().as_bytes());
    let archive = build.join("seed-sources").join(snap_id);
    let runtime = archive.join("seed/runtime");
    fs::create_dir_all(runtime.join("src")).unwrap();
    fs::write(runtime.join("src/lib.rs"), b"pinned runtime").unwrap();
    fs::write(runtime.join("Cargo.toml"), "pinned package").unwrap();
    let debug = runtime.join("target/debug/libcinchruntime.a");
    fs::create_dir_all(debug.parent().unwrap()).unwrap();
    fs::write(&debug, b"working debug runtime").unwrap();

    let mut ctx = ctx_in(repo_root(), build.to_path_buf());
    ctx.override_seed_inputs = Some((lock, Vec::new()));
    ctx.override_seed_sources = Some(files);
    ctx.run_hook = Some(Arc::new(|_, _, _, _, _| Ok(1)));
    let err = ctx.build_seed_runtime().unwrap_err();
    assert!(err.contains("optimized seed runtime did not build"), "{err}");
    assert_eq!(fs::read(&debug).unwrap(), b"working debug runtime");
}

fn admitted_provider_fixture(dir: &Path, ctx: &BootstrapContext) -> ProviderInfo {
    fs::create_dir_all(dir).unwrap();
    let cinch = dir.join("cinch");
    fs::write(&cinch, b"#!/bin/sh\nexit 0\n").unwrap();
    sys::set_mode(&cinch, 0o755).unwrap();
    let obj = dir.join("library.o");
    fs::write(&obj, b"verified library-only object").unwrap();
    let ll = dir.join("library.ll");
    fs::write(&ll, b"; verified library LLVM\n").unwrap();
    let rt = dir.join("libcinchruntime.a");
    fs::write(&rt, b"verified provider runtime").unwrap();
    let roots = dir.join("roots.json");
    fs::write(&roots, b"{\"schema\":1,\"units\":[]}\n").unwrap();
    let pkg = dir.join("library.cpk");
    let meta = json::obj([
        ("schema", Json::Int(1)),
        ("runtime_abi", Json::Int(10)),
        ("target", Json::Str("x86_64-unknown-linux-gnu".into())),
        ("word_size", Json::Int(64)),
        ("endian", Json::Str("little".into())),
        ("reclaim", Json::Bool(true)),
        ("self_describing", Json::Bool(true)),
        ("units", Json::Array(vec![])),
        ("constructors", json::obj([])),
        ("dictionaries", json::obj([])),
        ("method_families", Json::Array(vec![])),
        ("interfaces", Json::Array(vec![])),
    ]);
    fs::write(&pkg, pack(&[], Some(&meta)).unwrap()).unwrap();
    let mut artifacts = BTreeMap::new();
    for name in ["cinch", "library.o", "library.ll", "library.cpk", "libcinchruntime.a"] {
        artifacts.insert(
            name.to_string(),
            Json::Str(sha256::file_hash(&dir.join(name)).unwrap()),
        );
    }
    let artifacts_json = Json::Object(artifacts);
    let inputs = json::obj([
        ("protocol", Json::Int(3)),
        ("host", ctx.host.clone()),
        (
            "producer",
            bootstrap::read_json(&ctx.root.join("compiler/pins/library-provider.lock.json")),
        ),
        (
            "roots_sha256",
            Json::Str(sha256::file_hash(&roots).unwrap()),
        ),
        ("entry_sha256", Json::Str(sha256::digest(ENTRY))),
    ]);
    write_json(
        &dir.join("provider.json"),
        &json::obj([
            ("status", Json::Str("built".into())),
            ("inputs", inputs.clone()),
            ("artifacts", artifacts_json.clone()),
        ]),
    )
    .unwrap();
    let mut id_map = inputs.as_object().unwrap().clone();
    id_map.insert("artifacts".into(), artifacts_json);
    let identity = Json::Object(id_map);
    bootstrap_objects::selected_pinned_provider(dir, &identity).unwrap()
}

#[test]
fn test_stage1_cache_invalidated_when_seed_runtime_changes() {
    let _guard = ENV_LOCK.lock().unwrap();
    let saved_clang = env::var_os("CINCH_CLANG");
    let temp = TempDir::new("stage1-rt-cache-").unwrap();
    let build = temp.path();
    let fake_clang = write_fake_clang(build, "fake-clang.sh");
    env::set_var("CINCH_CLANG", &fake_clang);

    let mut files = BTreeMap::new();
    files.insert("Main.cinch".into(), b"frozen compiler source".to_vec());
    let builder = build.join("seed");
    fs::write(&builder, b"same seed compiler").unwrap();
    let runtime = build.join("target/release/libcinchruntime.a");
    fs::create_dir_all(runtime.parent().unwrap()).unwrap();
    fs::write(&runtime, b"optimized runtime A").unwrap();

    let compiler = build.join("stage1/cinch");
    let seed_ir = compiler.with_extension("ll");
    let builder_s = builder.to_string_lossy().into_owned();
    let compiler_c = compiler.clone();
    let seed_ir_c = seed_ir.clone();

    let mut ctx = ctx_in(repo_root(), build.to_path_buf());
    ctx.jobs = 1;
    let provider = admitted_provider_fixture(&build.join("admitted-provider"), &ctx);
    ctx.override_build_seed = Some(builder);
    ctx.frozen_sources = Some(files);
    ctx.override_seed_runtime = Some(runtime.clone());
    ctx.provider_hook = Some(Arc::new(move || Ok(provider.clone())));
    ctx.run_hook = Some(Arc::new(move |cmd, cwd, log, _, _| {
        if cmd[0] == builder_s {
            fs::write(
                &seed_ir_c,
                "target triple = \"x86_64-unknown-linux-gnu\"\ndefine i64 @main() {\n  ret i64 0\n}\n",
            )
            .unwrap();
            write_json(
                &cwd.join("build/Main.manifest.json"),
                &json::obj([(
                    "link",
                    json::obj([
                        ("words", Json::Array(vec![])),
                        ("native_objects", Json::Array(vec![])),
                        ("shared", Json::Bool(false)),
                    ]),
                )]),
            )
            .unwrap();
        } else {
            fs::write(&compiler_c, b"previous compiler").unwrap();
            sys::set_mode(&compiler_c, 0o755).unwrap();
        }
        fs::write(log, "").unwrap();
        Ok(0)
    }));

    assert_eq!(ctx.build_stage(1).unwrap(), compiler);
    assert!(!seed_ir.exists());

    let invokes = Arc::new(Mutex::new(0usize));
    let inv_c = Arc::clone(&invokes);
    let seed_ir_c2 = seed_ir.clone();
    ctx.run_hook = Some(Arc::new(move |_, _, _, _, _| {
        *inv_c.lock().unwrap() += 1;
        fs::write(&seed_ir_c2, b"failed linker input").unwrap();
        Ok(9)
    }));

    assert_eq!(ctx.build_stage(1).unwrap(), compiler);
    assert_eq!(*invokes.lock().unwrap(), 0);
    assert!(!seed_ir.exists());

    fs::write(&runtime, b"optimized runtime B").unwrap();
    assert!(ctx.build_stage(1).is_err());
    assert_eq!(*invokes.lock().unwrap(), 1);
    assert!(!compiler.exists());
    assert_eq!(fs::read(&seed_ir).unwrap(), b"failed linker input");

    if let Some(v) = saved_clang { env::set_var("CINCH_CLANG", v); } else { env::remove_var("CINCH_CLANG"); }
}

#[test]
fn test_stage1_releases_seed_ir_after_verified_link() {
    let _guard = ENV_LOCK.lock().unwrap();
    let saved_clang = env::var_os("CINCH_CLANG");
    let temp = TempDir::new("stage1-release-ir-").unwrap();
    let build = temp.path();
    let fake_clang = write_fake_clang(build, "fake-clang.sh");
    env::set_var("CINCH_CLANG", &fake_clang);

    let builder = build.join("selected-cinch");
    fs::write(&builder, b"Cinch frontend identity").unwrap();
    let runtime = build.join("target/release/libcinchruntime.a");
    fs::create_dir_all(runtime.parent().unwrap()).unwrap();
    fs::write(&runtime, b"pinned runtime identity").unwrap();
    let mut files = BTreeMap::new();
    files.insert("Main.cinch".into(), b"source supplied only to Cinch".to_vec());

    let compiler = build.join("stage1/cinch");
    let seed_ir = compiler.with_extension("ll");
    let modules_index = build.join("stage1/ir-modules/modules.json");
    let builder_s = builder.to_string_lossy().into_owned();
    let compiler_c = compiler.clone();
    let seed_ir_c = seed_ir.clone();
    let modules_index_c = modules_index.clone();

    let mut ctx = ctx_in(repo_root(), build.to_path_buf());
    ctx.jobs = 1;
    let provider = admitted_provider_fixture(&build.join("admitted-provider"), &ctx);
    ctx.override_build_seed = Some(builder);
    ctx.frozen_sources = Some(files);
    ctx.override_seed_runtime = Some(runtime);
    ctx.provider_hook = Some(Arc::new(move || Ok(provider.clone())));
    ctx.run_hook = Some(Arc::new(move |cmd, cwd, log, _, _| {
        if cmd[0] == builder_s {
            fs::write(
                &seed_ir_c,
                "target triple = \"x86_64-unknown-linux-gnu\"\ndefine i64 @main() {\n  ret i64 0\n}\n",
            )
            .unwrap();
            write_json(
                &cwd.join("build/Main.manifest.json"),
                &json::obj([(
                    "link",
                    json::obj([
                        ("words", Json::Array(vec![])),
                        ("native_objects", Json::Array(vec![])),
                        ("shared", Json::Bool(false)),
                    ]),
                )]),
            )
            .unwrap();
        } else {
            assert!(!seed_ir_c.exists());
            assert!(modules_index_c.is_file());
            fs::write(&compiler_c, b"linked compiler").unwrap();
            sys::set_mode(&compiler_c, 0o755).unwrap();
        }
        fs::write(log, "").unwrap();
        Ok(0)
    }));

    assert_eq!(ctx.build_stage(1).unwrap(), compiler);
    assert!(!seed_ir.exists());
    let inputs = bootstrap::read_json(&compiler.parent().unwrap().join("stage.json"))
        .get("inputs")
        .unwrap()
        .clone();
    assert!(cached(compiler.parent().unwrap(), &inputs));

    if let Some(v) = saved_clang { env::set_var("CINCH_CLANG", v); } else { env::remove_var("CINCH_CLANG"); }
}

#[test]
fn test_compiler_sources_keep_main_verbatim_without_synthetic_imports() {
    let ctx = BootstrapContext::from_env();
    let files = ctx.collect_compiler_sources(None).unwrap();
    let entry = String::from_utf8(files["Main.cinch"].clone()).unwrap();
    let original = fs::read_to_string(ctx.root.join("compiler/programs/Run.Pipeline.cinch")).unwrap();
    assert_eq!(entry, original);
    assert!(!entry.contains(" as CompilerSource"));

    assert!(COMPILER_PRELUDE.contains(&"data/array"));
    let array_src = fs::read(ctx.root.join("seed/prelude/data/array.cinch")).unwrap();
    assert_eq!(files["data/array.cinch"], array_src);
    let pkg = toml::parse(
        &fs::read_to_string(ctx.root.join("seed/prelude/package.toml")).unwrap(),
    )
    .unwrap();
    let base_names: Vec<String> = pkg
        .get("modules")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m.get_str("name").map(str::to_owned).or_else(|| {
            m.get_str("path").map(|p| p.trim_end_matches(".cinch").to_owned())
        }))
        .collect();
    assert!(!base_names.iter().any(|n| n == "data/array"));
}

#[test]
fn test_base_interfaces_cannot_stand_in_for_compiler_fixed_point_contracts() {
    let temp = TempDir::new("fp-contracts-").unwrap();
    let root = temp.path();
    let ctx = ctx_in(repo_root(), root.to_path_buf());
    let runtime_abi = ctx
        .library_provider_lock()
        .unwrap()
        .get_i64("runtime_abi")
        .unwrap();
    let template = checked_interface_fixture();
    let mut files = BTreeMap::new();
    files.insert("Main.cinch".into(), b"source".to_vec());
    files.insert("cinch/check.cinch".into(), b"source".to_vec());

    let contract = |name: &str, abi: i64| -> (String, String, Json) {
        let mut m = template.as_object().unwrap().clone();
        m.insert("module".into(), Json::Str(name.into()));
        m.insert("runtime_abi".into(), Json::Int(abi as i128));
        let doc = Json::Object(m);
        let h = interface_hash(&doc).unwrap();
        (name.to_string(), h, doc)
    };

    fs::write(root.join("base.cpk"), pack(&[contract("Data.Core", runtime_abi)], None).unwrap())
        .unwrap();
    let err = ctx.require_compiler_interfaces(root, &files).unwrap_err();
    assert!(err.contains("missing actual compiler interface package"), "{err}");

    let produced = root.join("compiler.ll.cpk");
    fs::write(&produced, pack(&[contract("Main", runtime_abi)], None).unwrap()).unwrap();
    let err = ctx.require_compiler_interfaces(root, &files).unwrap_err();
    assert!(err.contains("compiler interface modules differ"), "{err}");

    fs::write(
        &produced,
        pack(
            &[contract("Main", runtime_abi), contract("cinch/check", runtime_abi)],
            None,
        )
        .unwrap(),
    )
    .unwrap();
    ctx.require_compiler_interfaces(root, &files).unwrap();

    let wrong_abi = if runtime_abi == 6 { 5 } else { 6 };
    fs::write(
        &produced,
        pack(
            &[contract("Main", wrong_abi), contract("cinch/check", runtime_abi)],
            None,
        )
        .unwrap(),
    )
    .unwrap();
    let err = ctx.require_compiler_interfaces(root, &files).unwrap_err();
    assert!(err.contains("wrong runtime ABI"), "{err}");

    let (name, _, doc) = contract("Main", runtime_abi);
    fs::write(
        &produced,
        pack(&[(name, "incorrect".into(), doc), contract("cinch/check", runtime_abi)], None)
            .unwrap(),
    )
    .unwrap();
    let err = ctx.require_compiler_interfaces(root, &files).unwrap_err();
    assert!(err.contains("invalid packed interface identity"), "{err}");
}

#[test]
fn test_runtime_abi_preparation_and_source_identity() {
    let ctx = BootstrapContext::from_env();
    let live = fs::read(ctx.root.join("compiler/cinch/runtime-abi.cinch")).unwrap();
    assert_eq!(live, runtime_abi_source(10).unwrap());
    let lock = ctx.library_provider_lock().unwrap();
    let mut hashes = BTreeSet::new();
    for &abi in RUNTIME_ABIS {
        let mut custom = ctx.clone();
        let mut lock_m = lock.as_object().unwrap().clone();
        lock_m.insert("runtime_abi".into(), Json::Int(abi as i128));
        custom.override_library_lock = Some(Json::Object(lock_m));
        let prep = custom.collect_compiler_sources(None).unwrap();
        let expected_prefix = bootstrap::runtime_abi_source_for_root(&ctx.root, abi).unwrap();
        assert!(
            prep["cinch/runtime-abi.cinch"].starts_with(&expected_prefix),
            "cinch/runtime-abi.cinch missing runtime_abi_source_for_root prefix for ABI {abi}"
        );
        assert!(prep["cinch/runtime-abi.cinch"].starts_with(&runtime_abi_source(abi).unwrap()));
        hashes.insert(source_hash(&prep));
    }
    assert_eq!(hashes.len(), RUNTIME_ABIS.len());
    for invalid in [0, 4, 99] {
        assert!(runtime_abi_source(invalid).is_err());
    }
}

#[test]
fn test_environment_and_heap_caps() {
    let _guard = ENV_LOCK.lock().unwrap();
    let saved_jobs = env::var_os("CARGO_BUILD_JOBS");
    let saved_threads = env::var_os("RUST_TEST_THREADS");
    let saved_heap = env::var_os("CINCH_HEAP_LIMIT");
    let saved_cj = env::var_os("CINCH_CARGO_JOBS");

    env::set_var("CARGO_BUILD_JOBS", "32");
    env::set_var("RUST_TEST_THREADS", "32");
    env::remove_var("CINCH_CARGO_JOBS");
    env::remove_var("CINCH_HEAP_LIMIT");
    let e = bootstrap::environment().unwrap();
    assert_eq!(e["CARGO_BUILD_JOBS"], "1");
    assert_eq!(e["RUST_TEST_THREADS"], "1");
    for p in ["DEV", "TEST", "RELEASE"] {
        assert_eq!(e[&format!("CARGO_PROFILE_{p}_CODEGEN_UNITS")], "1");
    }

    for good in ["1M", "2G", "2147483648", "0001k"] {
        assert!(validate_heap_limit(good).is_ok(), "{good}");
    }
    for bad in ["0", "3G", "2147483649", "bad", ""] {
        assert!(validate_heap_limit(bad).is_err(), "{bad}");
    }

    if let Some(v) = saved_jobs { env::set_var("CARGO_BUILD_JOBS", v); } else { env::remove_var("CARGO_BUILD_JOBS"); }
    if let Some(v) = saved_threads { env::set_var("RUST_TEST_THREADS", v); } else { env::remove_var("RUST_TEST_THREADS"); }
    if let Some(v) = saved_heap { env::set_var("CINCH_HEAP_LIMIT", v); } else { env::remove_var("CINCH_HEAP_LIMIT"); }
    if let Some(v) = saved_cj { env::set_var("CINCH_CARGO_JOBS", v); } else { env::remove_var("CINCH_CARGO_JOBS"); }
}

#[test]
fn test_source_identity_and_record_build_invariants() {
    let mut a = BTreeMap::new();
    a.insert("B.cinch".into(), b"b".to_vec());
    a.insert("A.cinch".into(), b"a".to_vec());
    let mut b = BTreeMap::new();
    b.insert("A.cinch".into(), b"a".to_vec());
    b.insert("B.cinch".into(), b"b".to_vec());
    assert_eq!(source_hash(&a), source_hash(&b));
    assert_eq!(bundle(&a), bundle(&b));

    let temp = TempDir::new("record-build-").unwrap();
    let dir = temp.path();
    let log = dir.join("build.log");
    fs::write(&log, "").unwrap();

    // Missing executable -> failed
    assert!(record_build(dir, &json::obj([("built_by_stage", Json::Int(1))]), 0, &log).is_err());
    assert_eq!(bootstrap::read_json(&dir.join("stage.json")).get_str("status"), Some("failed"));

    // Executable without IR/report -> failed
    let exe = dir.join("cinch");
    fs::write(&exe, b"compiler").unwrap();
    sys::set_mode(&exe, 0o755).unwrap();
    assert!(record_build(dir, &json::obj([("built_by_stage", Json::Int(1))]), 0, &log).is_err());

    // Valid self-build -> cached & invalidated on tamper
    fs::write(dir.join("compiler.ll"), "IR").unwrap();
    fs::write(dir.join("base.cpk"), b"packed interfaces").unwrap();
    fs::write(dir.join("base-objects.json"), "{}").unwrap();
    fs::write(dir.join("link-report.txt"), "clang-exit: 0\nartifact-exit: 1\n").unwrap();
    let inputs = json::obj([
        ("built_by_stage", Json::Int(1)),
        ("source_sha256", Json::Str("original".into())),
    ]);
    record_build(dir, &inputs, 0, &log).unwrap();
    assert!(cached(dir, &inputs));
    let changed_inputs = json::obj([
        ("built_by_stage", Json::Int(1)),
        ("source_sha256", Json::Str("changed".into())),
    ]);
    assert!(!cached(dir, &changed_inputs));
    let mut rec = bootstrap::read_json(&dir.join("stage.json"));
    rec.as_object_mut()
        .unwrap()
        .get_mut("artifacts")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("compiler.ll");
    write_json(&dir.join("stage.json"), &rec).unwrap();
    assert!(!cached(dir, &inputs));
    record_build(dir, &inputs, 0, &log).unwrap();
    fs::write(dir.join("compiler.ll"), "corrupt").unwrap();
    assert!(!cached(dir, &inputs));

    // Bad artifact-exit -> failed
    fs::write(dir.join("link-report.txt"), "clang-exit: 0\nartifact-exit: 73\n").unwrap();
    assert!(record_build(dir, &json::obj([("built_by_stage", Json::Int(1))]), 0, &log).is_err());
}

fn provider_fixture(runtime: &Path) -> ProviderInfo {
    let parent = runtime.parent().unwrap();
    let library = parent.join("library.o");
    let metadata = parent.join("library.cpk");
    if !library.exists() {
        fs::write(&library, b"verified library-only object").unwrap();
        let meta = json::obj([
            ("units", Json::Array(vec![])),
            ("constructors", json::obj([])),
            ("dictionaries", json::obj([])),
            ("method_families", Json::Array(vec![])),
            ("interfaces", Json::Array(vec![])),
        ]);
        fs::write(&metadata, pack(&[], Some(&meta)).unwrap()).unwrap();
    }
    ProviderInfo {
        runtime: runtime.to_path_buf(),
        object: library.clone(),
        configuration: json::obj([
            ("schema", Json::Int(1)),
            ("target", Json::Str("x86_64-unknown-linux-gnu".into())),
            ("object", Json::Str(library.to_string_lossy().into_owned())),
            ("metadata", Json::Str(metadata.to_string_lossy().into_owned())),
            ("object_sha256", Json::Str(sha256::file_hash(&library).unwrap())),
            ("metadata_sha256", Json::Str(sha256::file_hash(&metadata).unwrap())),
        ]),
        interface_package: metadata.clone(),
        identity: json::obj([
            ("producer_sha256", Json::Str("verified library producer".into())),
            ("runtime_abi", Json::Int(5)),
            (
                "artifacts",
                json::obj([("library.cpk", Json::Str(sha256::file_hash(&metadata).unwrap()))]),
            ),
        ]),
    }
}

#[test]
fn test_typed_self_build_and_cache_invalidation_and_error_paths() {
    let _guard = ENV_LOCK.lock().unwrap();
    let saved_clang = env::var_os("CINCH_CLANG");

    let temp = TempDir::new("build-self-").unwrap();
    let root = temp.path();
    let runtime = root.join("libcinchruntime.a");
    fs::write(&runtime, b"pinned runtime identity").unwrap();
    let mut files = BTreeMap::new();
    files.insert("Main.cinch".into(), b"main: Int\nmain = 0\n".to_vec());
    let directory = root.join("stage2");

    // Valid Main packed interface template for publish_interfaces = true
    let main_doc = checked_interface_fixture();
    let main_cpk_template = root.join("main-template.cpk");
    fs::write(
        &main_cpk_template,
        pack(&[("Main".into(), interface_hash(&main_doc).unwrap(), main_doc)], None).unwrap(),
    )
    .unwrap();

    let builder_log = root.join("builder-calls.log");
    let link_log = root.join("link-calls.log");
    let builder = root.join("selected-cinch.sh");
    fs::write(
        &builder,
        format!(
            "#!/bin/sh\n\
             echo \"$*\" >> '{}'\n\
             for last; do true; done\n\
             printf 'define i64 @main() {{ ret i64 0 }}\\n' > \"$last\"\n\
             if [ \"$1\" = \"--emit-ir-with-interfaces\" ]; then\n\
               cp '{}' \"$last.cpk\"\n\
             fi\n\
             exit 0\n",
            builder_log.display(),
            main_cpk_template.display(),
        ),
    )
    .unwrap();
    sys::set_mode(&builder, 0o755).unwrap();

    let fake_clang = root.join("selected-clang.sh");
    fs::write(
        &fake_clang,
        format!(
            "#!/bin/sh\n\
             if [ \"$1\" = \"--version\" ]; then echo 'clang fake 1.0'; exit 0; fi\n\
             out=''\n\
             prev=''\n\
             is_compile=0\n\
             for a in \"$@\"; do\n\
               if [ \"$a\" = \"-c\" ]; then is_compile=1; fi\n\
               if [ \"$prev\" = \"-o\" ]; then out=\"$a\"; fi\n\
               prev=\"$a\"\n\
             done\n\
             if [ \"$is_compile\" = \"0\" ]; then\n\
               echo \"$out\" >> '{}'\n\
               printf '#!/bin/sh\\nexit 1\\n' > \"$out\"\n\
               chmod +x \"$out\"\n\
             elif [ -n \"$out\" ]; then\n\
               printf 'obj' > \"$out\"\n\
             fi\n\
             exit 0\n",
            link_log.display(),
        ),
    )
    .unwrap();
    sys::set_mode(&fake_clang, 0o755).unwrap();
    env::set_var("CINCH_CLANG", &fake_clang);

    let line_count = |p: &Path| -> usize {
        fs::read_to_string(p).map(|s| s.lines().count()).unwrap_or(0)
    };

    let rt_c = runtime.clone();
    let mut ctx = ctx_in(repo_root(), root.to_path_buf());
    ctx.pgo = false;
    ctx.jobs = 1;
    ctx.provider_hook = Some(Arc::new(move || Ok(provider_fixture(&rt_c))));

    ctx.build_self(&builder, &files, &directory, 1, None, Some(false), 2, true, None)
        .unwrap();
    assert_eq!(line_count(&link_log), 1);
    assert_eq!(
        fs::read_to_string(directory.join("link-report.txt")).unwrap(),
        "clang-exit: 0\nartifact-exit: 1\n"
    );
    // Cache hit does not re-link
    ctx.build_self(&builder, &files, &directory, 1, None, Some(false), 2, true, None)
        .unwrap();
    assert_eq!(line_count(&link_log), 1);

    // Changing runtime archive invalidates cache
    fs::write(&runtime, b"different runtime object").unwrap();
    ctx.build_self(&builder, &files, &directory, 1, None, Some(false), 2, true, None)
        .unwrap();
    assert_eq!(line_count(&link_log), 2);

    // Changing library.o invalidates cache
    fs::write(root.join("library.o"), b"different native library object").unwrap();
    ctx.build_self(&builder, &files, &directory, 1, None, Some(false), 2, true, None)
        .unwrap();
    assert_eq!(line_count(&link_log), 3);

    // Corrupting base-objects.json invalidates cache
    fs::write(directory.join("base-objects.json"), "corrupted").unwrap();
    ctx.build_self(&builder, &files, &directory, 1, None, Some(false), 2, true, None)
        .unwrap();
    assert_eq!(line_count(&link_log), 4);

    // Corrupting base.cpk invalidates cache
    fs::write(directory.join("base.cpk"), "corrupted").unwrap();
    ctx.build_self(&builder, &files, &directory, 1, None, Some(false), 2, true, None)
        .unwrap();
    assert_eq!(line_count(&link_log), 5);

    // Typed refusal never calls linker
    let dir2 = root.join("stage2-refused");
    let links_before_refusal = line_count(&link_log);
    let refusing_builder = root.join("refusing-cinch.sh");
    fs::write(
        &refusing_builder,
        "#!/bin/sh\n\
         for last; do true; done\n\
         printf 'bootstrap.runtime-ir:1:1: unavailable layout' > \"$last.diagnostics\"\n\
         exit 5\n",
    )
    .unwrap();
    sys::set_mode(&refusing_builder, 0o755).unwrap();
    let err = ctx
        .build_self(&refusing_builder, &files, &dir2, 1, None, Some(false), 2, true, None)
        .unwrap_err();
    assert!(err.contains("unavailable layout"), "{err}");
    assert_eq!(line_count(&link_log), links_before_refusal);
    assert!(!dir2.join("cinch").exists());

    // Link failure is visible
    let dir3 = root.join("stage2-linkfail");
    let failing_clang = root.join("failing-clang.sh");
    fs::write(
        &failing_clang,
        "#!/bin/sh\n\
         if [ \"$1\" = \"--version\" ]; then echo 'clang fake 1.0'; exit 0; fi\n\
         out=''\n\
         prev=''\n\
         is_compile=0\n\
         for a in \"$@\"; do\n\
           if [ \"$a\" = \"-c\" ]; then is_compile=1; fi\n\
           if [ \"$prev\" = \"-o\" ]; then out=\"$a\"; fi\n\
           prev=\"$a\"\n\
         done\n\
         if [ \"$is_compile\" = \"1\" ]; then\n\
           printf 'obj' > \"$out\"\n\
           exit 0\n\
         fi\n\
         echo 'linker rejected the runtime archive' >&2\n\
         exit 19\n",
    )
    .unwrap();
    sys::set_mode(&failing_clang, 0o755).unwrap();
    env::set_var("CINCH_CLANG", &failing_clang);
    let err = ctx
        .build_self(&builder, &files, &dir3, 1, None, Some(false), 2, true, None)
        .unwrap_err();
    assert!(err.contains("linker rejected"), "{err}");
    assert!(!dir3.join("cinch").exists());

    if let Some(v) = saved_clang { env::set_var("CINCH_CLANG", v); } else { env::remove_var("CINCH_CLANG"); }
}

#[test]
fn test_seed_archive_cannot_escape_snapshot_or_add_links() {
    for (name, kind) in [("../escape", b'0'), ("seed/link", b'2')] {
        let archive = tar::build_test_tar(&[(name, kind, "/outside", b"bad")]);
        let temp = TempDir::new("tar-safe-").unwrap();
        assert!(tar::extract_safe(&archive, temp.path()).is_err());
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}

#[test]
fn test_unchanged_compiler_behavior_cannot_pass_changed_source_gate() {
    let temp = TempDir::new("changed-src-").unwrap();
    let dir = temp.path();
    let compiler = dir.join("unchanged-compiler");
    fs::write(
        &compiler,
        "#!/bin/sh\nprintf 'bootstrap.check: type mismatch' > \"$2.diagnostics\"\nexit 4\n",
    )
    .unwrap();
    sys::set_mode(&compiler, 0o755).unwrap();
    let product = dir.join("changed-source/stage2");
    fs::create_dir_all(&product).unwrap();
    let mut files = BTreeMap::new();
    files.insert("cinch/check.cinch".into(), b"  rung = \"bootstrap.check\"\n".to_vec());
    let ctx = ctx_in(repo_root(), dir.to_path_buf());
    let err = ctx
        .verify_changed_source_probe(&product, &compiler, &files)
        .unwrap_err();
    assert!(err.contains("changed diagnostic behavior"), "{err}");
    assert!(!product.join("probe/checked.json").exists());
}

#[test]
fn test_nix_and_workflow_cover_all_compiler_prelude_sources_and_prebuilt_distinction() {
    let root = repo_root();
    let nix_text = fs::read_to_string(root.join("tooling/nix/default.nix")).unwrap();
    let workflow_text = fs::read_to_string(root.join(".github/workflows/ladder-cache.yml")).unwrap();
    assert!(workflow_text.contains("compiler/cinch/**"));
    let nix_covers_all_prelude = nix_text.contains("(src + \"/seed/prelude\")");
    let workflow_covers_all_prelude = workflow_text.contains("\"seed/prelude/**\"");
    let ctx = BootstrapContext::from_env();
    for name in ctx.collect_compiler_sources(None).unwrap().keys() {
        if name.starts_with("cinch/") || name == "Main.cinch" || !name.ends_with(".cinch") {
            continue;
        }
        let rel = format!("seed/prelude/{name}");
        assert!(root.join(&rel).is_file(), "missing prelude file {rel}");
        assert!(
            nix_covers_all_prelude || nix_text.contains(&format!("/{rel}\"")),
            "{rel} missing from tooling/nix/default.nix"
        );
        assert!(
            workflow_covers_all_prelude || workflow_text.contains(&format!("\"{rel}\"")),
            "{rel} missing from .github/workflows/ladder-cache.yml"
        );
    }

    assert!(nix_text.contains("${seedLock.source_sha256}/cinch"));
    assert!(nix_text.contains("${providerLock.source_sha256}/cinch"));

    let _guard = ENV_LOCK.lock().unwrap();
    let temp = TempDir::new("prebuilt-").unwrap();
    let rev = "a".repeat(40);
    let seed_sha = "1".repeat(64);
    let prov_sha = "2".repeat(64);
    for sha in [&seed_sha, &prov_sha] {
        let exe = temp.path().join(sha).join("cinch");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "#!/bin/sh\nexit 0\n").unwrap();
        sys::set_mode(&exe, 0o755).unwrap();
    }
    env::set_var("CINCH_PREBUILT_COMPILERS", temp.path());
    assert_eq!(
        ctx.prebuilt_compiler(&rev, Some(&seed_sha)).unwrap(),
        Some(temp.path().join(&seed_sha).join("cinch"))
    );
    assert_eq!(
        ctx.prebuilt_compiler(&rev, Some(&prov_sha)).unwrap(),
        Some(temp.path().join(&prov_sha).join("cinch"))
    );
    env::remove_var("CINCH_PREBUILT_COMPILERS");
}

// ---------------------------------------------------------------- test_bootstrap_interfaces.py

#[test]
fn test_contract_validation_and_dependencies() {
    let doc = checked_interface_fixture();
    validate_contract(&doc, 6).unwrap();

    let mut child_m = doc.as_object().unwrap().clone();
    child_m.insert("module".into(), Json::Str("Client".into()));
    child_m.insert(
        "imports".into(),
        Json::Array(vec![json::obj([
            ("module", Json::Str("Main".into())),
            ("iface_hash", Json::Str(interface_hash(&doc).unwrap())),
        ])]),
    );
    let child = Json::Object(child_m);
    let mut docs = BTreeMap::new();
    docs.insert("Main".into(), doc.clone());
    docs.insert("Client".into(), child.clone());
    verify_dependencies(&docs, &BTreeMap::new()).unwrap();

    // Missing / stale / duplicate dependency rejected
    let mut only_client = BTreeMap::new();
    only_client.insert("Client".into(), child.clone());
    assert!(verify_dependencies(&only_client, &BTreeMap::new()).is_err());

    let mut changed = doc.clone();
    changed
        .as_object_mut()
        .unwrap()
        .get_mut("exports")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .get_mut("values")
        .unwrap()
        .as_array_mut()
        .unwrap()[0]
        .as_object_mut()
        .unwrap()
        .insert("scheme".into(), Json::Str("Bool".into()));
    let mut stale = BTreeMap::new();
    stale.insert("Main".into(), changed);
    stale.insert("Client".into(), child.clone());
    assert!(verify_dependencies(&stale, &BTreeMap::new()).is_err());

    // Malformed contracts rejected
    let mut bad_abi = doc.clone();
    bad_abi.as_object_mut().unwrap().insert("runtime_abi".into(), Json::Int(5));
    assert!(validate_contract(&bad_abi, 6).is_err());

    let mut bad_schema = doc.clone();
    bad_schema.as_object_mut().unwrap().insert("schema".into(), Json::Bool(true));
    assert!(validate_contract(&bad_schema, 6).is_err());

    let mut bad_src = doc.clone();
    bad_src
        .as_object_mut()
        .unwrap()
        .insert("source_hash".into(), Json::Str("not-a-content-hash".into()));
    assert!(validate_contract(&bad_src, 6).is_err());

    // Noncanonical and duplicate keys rejected by read_contract
    let temp = TempDir::new("contract-read-").unwrap();
    let p = temp.path().join("Main.cinchif");
    fs::write(&p, contracts::canonical(&doc)).unwrap();
    assert_eq!(read_contract(&p).unwrap(), doc);
    fs::write(&p, doc.to_pretty()).unwrap();
    assert!(read_contract(&p).is_err());
    fs::write(&p, r#"{"module":"Main","module":"Other"}"#).unwrap();
    assert!(read_contract(&p).is_err());
}

#[test]
fn test_final_consumer_uses_self_built_compiler_and_emitted_contracts() {
    let base_doc = checked_interface_fixture();
    for runtime_abi in [5i64, 6, 7] {
        let mut doc_m = base_doc.as_object().unwrap().clone();
        doc_m.insert("runtime_abi".into(), Json::Int(runtime_abi as i128));
        let doc = Json::Object(doc_m);
        let mut dep_m = doc.as_object().unwrap().clone();
        dep_m.insert("module".into(), Json::Str("cinch/check".into()));
        let dep = Json::Object(dep_m);

        let temp = TempDir::new("consumer-").unwrap();
        let root = temp.path();
        fs::write(root.join("cinch"), b"self-built compiler").unwrap();
        fs::write(
            root.join("compiler.ll.cpk"),
            pack(
                &[
                    ("Main".into(), interface_hash(&doc).unwrap(), doc.clone()),
                    ("cinch/check".into(), interface_hash(&dep).unwrap(), dep.clone()),
                ],
                None,
            )
            .unwrap(),
        )
        .unwrap();
        fs::write(root.join("base.cpk"), pack(&[], None).unwrap()).unwrap();
        let mut files = BTreeMap::new();
        files.insert("Main.cinch".into(), b"import cinch/check\n".to_vec());
        files.insert("cinch/check.cinch".into(), b"checked source".to_vec());

        let mut ctx = ctx_in(repo_root(), root.to_path_buf());
        ctx.override_library_lock = Some(json::obj([("runtime_abi", Json::Int(runtime_abi as i128))]));
        let dep_c = dep.clone();
        ctx.run_hook = Some(Arc::new(move |cmd, cwd, _, _, _| {
            assert_eq!(&cmd[1..3], &["--check-types", "--interfaces"]);
            assert!(cmd[3].ends_with(".cpk"));
            let pkg_bytes = fs::read(&cmd[3]).unwrap();
            let docs = PackedInterfaces::parse(&pkg_bytes).unwrap().documents().unwrap();
            assert_eq!(docs, vec![("cinch/check".into(), interface_hash(&dep_c).unwrap(), dep_c.clone())]);
            fs::write(cwd.join("entry.diagnostics"), "").unwrap();
            Ok(0)
        }));
        ctx.check_interface_consumer(root, &files).unwrap();
        assert_eq!(
            bootstrap::read_json(&root.join("interface-consumer/checked.json")).get_str("status"),
            Some("passed")
        );

        // Nonempty diagnostics or nonzero exit must fail
        ctx.run_hook = Some(Arc::new(|_, cwd, _, _, _| {
            fs::write(cwd.join("entry.diagnostics"), "missing defining contract").unwrap();
            Ok(0)
        }));
        assert!(ctx.check_interface_consumer(root, &files).is_err());
    }
}

// ---------------------------------------------------------------- test_bootstrap_objects.py

#[test]
fn test_requested_roots_decodes_defining_identities() {
    let function = "i.Data$2eList$2ereverse";
    let factory = "i.Data$2eList$2eFromList_List";
    let signature = "i.Library$2e$ce$a0";
    let lines = [
        format!("bootstrap.runtime-ir:1:2: checked external variant is absent from the runtime object: {function} [T]"),
        format!("bootstrap.runtime-ir:1:3: checked external variant is absent from the runtime object: {function} [R]"),
        format!("bootstrap.runtime-ir:1:4: checked factory variant is absent from the runtime object: {factory} [O]"),
        format!("bootstrap.runtime-ir:2:1: method representation has no planned declaring-class slot: {signature}:3 [RT]"),
        format!("bootstrap.check:1:2: checked external variant is absent from the runtime object: {function} [T]"),
        format!("bootstrap.runtime-ir:1:2: checked external variant is absent from the runtime object: {function} [P]"),
        "bootstrap.runtime-ir:1:2: checked external variant is absent from the runtime object: i.$ed$a0$80 [R]".into(),
    ];
    let text = format!("{}\n{}", lines.join("\n"), lines.join("\n"));
    let roots = requested_roots(&text);
    let expected = json::obj([
        ("schema", Json::Int(1)),
        (
            "units",
            Json::Array(vec![
                json::obj([("symbol", Json::Str("Data.List.reverse".into())), ("classes", Json::Str("R".into()))]),
                json::obj([("symbol", Json::Str("Data.List.reverse".into())), ("classes", Json::Str("T".into()))]),
            ]),
        ),
        (
            "dictionaries",
            Json::Array(vec![json::obj([
                ("symbol", Json::Str("Data.List.FromList_List".into())),
                ("classes", Json::Str("O".into())),
            ])]),
        ),
        (
            "methods",
            Json::Array(vec![json::obj([
                ("class", Json::Str("Library.Π".into())),
                ("slot", Json::Int(3)),
                ("own", Json::Str("RT".into())),
            ])]),
        ),
    ]);
    assert_eq!(roots, expected);
}

#[test]
fn test_library_provider_concurrent_build_and_corrupt_rebuild() {
    let temp = TempDir::new("lib-prov-").unwrap();
    let dir = temp.path();
    let root = dir.join("checkout");
    fs::create_dir_all(root.join("compiler/pins")).unwrap();
    let lock = json::obj([
        ("schema", Json::Int(1)),
        ("runtime_abi", Json::Int(10)),
        ("revision", Json::Str("a".repeat(40))),
        ("source_sha256", Json::Str("b".repeat(64))),
    ]);
    write_json(&root.join("compiler/pins/library-provider.lock.json"), &lock).unwrap();
    fs::create_dir_all(root.join("compiler/cinch")).unwrap();
    fs::write(root.join("compiler/cinch/runtime-abi.cinch"), runtime_abi_source(10).unwrap()).unwrap();
    write_json(
        &root.join("compiler/pins/library-object-roots.json"),
        &json::obj([("schema", Json::Int(1)), ("units", Json::Array(vec![]))]),
    )
    .unwrap();
    let snapshot = dir.join("pinned-source");
    fs::create_dir_all(snapshot.join("seed/prelude")).unwrap();
    fs::write(
        snapshot.join("seed/prelude/package.toml"),
        "modules = [{ name = \"Data.Core\" }]\n",
    )
    .unwrap();

    let calls = Arc::new(Mutex::new(0usize));
    let calls_c = Arc::clone(&calls);
    let mut ctx = ctx_in(root, dir.join("build"));
    ctx.override_library_snapshot = Some(snapshot);
    ctx.run_hook = Some(Arc::new(move |args, _cwd, log, _, _| {
        *calls_c.lock().unwrap() += 1;
        fs::write(log, "observed producer command").unwrap();
        if args[0] == "cargo" {
            let td_pos = args.iter().position(|a| a == "--target-dir").unwrap();
            let target = PathBuf::from(&args[td_pos + 1]);
            fs::create_dir_all(target.join("release")).unwrap();
            if args.iter().any(|a| a == "--bin") {
                let bin = target.join("release/cinch");
                fs::write(&bin, "#!/bin/sh\nexit 0\n").unwrap();
                sys::set_mode(&bin, 0o755).unwrap();
            } else {
                fs::write(target.join("release/libcinchruntime.a"), b"matching runtime").unwrap();
            }
        } else {
            assert_eq!(args[1], "emit-object");
            assert_eq!(fs::read(&args[2]).unwrap(), ENTRY);
            let output = PathBuf::from(args.last().unwrap());
            fs::write(&output, b"native library code").unwrap();
            fs::write(output.with_extension("ll"), b"native library LLVM").unwrap();
            let core_doc = json::obj([
                ("schema", Json::Int(10)),
                ("module", Json::Str("Data.Core".into())),
                ("imports", Json::Array(vec![])),
                ("exports", json::obj([("values", Json::Array(vec![]))])),
            ]);
            let root_doc = json::obj([
                ("schema", Json::Int(10)),
                ("module", Json::Str("CinchBaseObject".into())),
                ("imports", Json::Array(vec![])),
                ("exports", json::obj([("values", Json::Array(vec![]))])),
            ]);
            let metadata = json::obj([
                ("schema", Json::Int(1)),
                ("runtime_abi", Json::Int(10)),
                ("word_size", Json::Int(64)),
                ("endian", Json::Str("little".into())),
                ("reclaim", Json::Bool(true)),
                ("self_describing", Json::Bool(true)),
                ("target", Json::Str("test-host".into())),
                (
                    "interfaces",
                    Json::Array(vec![
                        json::obj([
                            ("module", Json::Str("Data.Core".into())),
                            ("iface_hash", Json::Str("Data.Core-hash".into())),
                            ("interface", core_doc.clone()),
                        ]),
                        json::obj([
                            ("module", Json::Str("CinchBaseObject".into())),
                            ("iface_hash", Json::Str("CinchBaseObject-hash".into())),
                            ("interface", root_doc),
                        ]),
                    ]),
                ),
                ("units", Json::Array(vec![json::obj([("symbol", Json::Str("CinchBaseObject.marker".into()))])])),
            ]);
            let data = pack(
                &[("Data.Core".into(), "Data.Core-hash".into(), core_doc)],
                Some(&metadata),
            )
            .unwrap();
            fs::write(output.with_extension("cpk"), data).unwrap();
        }
        Ok(0)
    }));

    let results: Vec<ProviderInfo> = thread::scope(|s| {
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let c = ctx.clone();
                s.spawn(move || bootstrap_objects::provider(&c).unwrap())
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(results.iter().all(|r| r == &results[0]));
    assert_eq!(*calls.lock().unwrap(), 3);
    assert_eq!(
        packed_manifest(&fs::read(&results[0].interface_package).unwrap()).unwrap(),
        vec![("Data.Core".into(), "Data.Core-hash".into())]
    );

    bootstrap_objects::provider(&ctx).unwrap();
    assert_eq!(*calls.lock().unwrap(), 3);

    fs::write(&results[0].object, b"corrupted").unwrap();
    bootstrap_objects::provider(&ctx).unwrap();
    assert_eq!(*calls.lock().unwrap(), 6);

    fs::write(&results[0].interface_package, b"corrupted").unwrap();
    bootstrap_objects::provider(&ctx).unwrap();
    assert_eq!(*calls.lock().unwrap(), 9);
}

#[test]
fn test_admitted_interface_identities_and_source_pin_check() {
    let base = json::obj([
        ("module", Json::Str("Data.Core".into())),
        ("imports", Json::Array(vec![])),
    ]);
    let metadata = json::obj([
        (
            "interfaces",
            Json::Array(vec![json::obj([
                ("module", Json::Str("Data.Core".into())),
                ("iface_hash", Json::Str("hash".into())),
                ("interface", base),
            ])]),
        ),
        (
            "units",
            Json::Array(
                ["<builtin>.Fin", "Tuple.2@OT", "cinch.prim.eqChar", "cinch.runtime.bytesGet"]
                    .iter()
                    .map(|s| json::obj([("symbol", Json::Str((*s).into()))]))
                    .collect(),
            ),
        ),
    ]);
    let pkg = json::obj([("modules", Json::Array(vec![json::obj([("name", Json::Str("Data.Core".into()))])]))]);
    assert_eq!(
        admitted_interface_identities(&metadata, &pkg).unwrap(),
        vec![("Data.Core".into(), "hash".into())]
    );

    let mut bad_meta = metadata.clone();
    bad_meta
        .as_object_mut()
        .unwrap()
        .get_mut("units")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(json::obj([("symbol", Json::Str("Tuple.Compiler.infer".into()))]));
    assert!(admitted_interface_identities(&bad_meta, &pkg).is_err());

    let bad_pkg = json::obj([("modules", Json::Array(vec![json::obj([("name", Json::Str("cinch/check".into()))])]))]);
    assert!(admitted_interface_identities(&metadata, &bad_pkg).is_err());

    // Existing snapshot checked against source_sha256
    let temp = TempDir::new("snap-pin-").unwrap();
    let sha = "a".repeat(64);
    fs::create_dir_all(temp.path().join("library-sources").join(&sha)).unwrap();
    let mut ctx = ctx_in(repo_root(), temp.path().to_path_buf());
    let mut fake = BTreeMap::new();
    fake.insert("compiler/src/lib.rs".into(), b"changed".to_vec());
    ctx.override_seed_sources = Some(fake);
    let err = source_snapshot(&ctx, &json::obj([("source_sha256", Json::Str(sha))])).unwrap_err();
    assert!(err.contains("sources changed"), "{err}");
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}
