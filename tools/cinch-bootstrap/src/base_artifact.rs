//! Fresh embedded-family base artifacts; never substitute pinned or shadow sources.
use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};
use crate::{bootstrap::{self, BootstrapContext}, bootstrap_interfaces::content_hash, bootstrap_objects::{self}, json::{self, Json}, sha256, sys, toml};
fn string(value: impl AsRef<Path>) -> Json { Json::Str(value.as_ref().to_string_lossy().into_owned()) }
fn hash(path: &Path) -> Result<Json, String> { sha256::file_hash(path).map(Json::Str).map_err(|e| format!("hash {}: {e}", path.display())) }
fn copy(source: &Path, destination: &Path) -> Result<(), String> { if let Some(parent) = destination.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; } fs::copy(source, destination).map(|_| ()).map_err(|e| format!("copy {} -> {}: {e}", source.display(), destination.display())) }
pub fn missing_list_object_variant(name: &str, code: i32, diagnostics: &str) -> bool {
    name == "list-string-O" && code == 5 && bootstrap_objects::requested_roots(diagnostics).get("units").and_then(Json::as_array).map_or(false, |units| units.iter().any(|unit| matches!(unit.get_str("symbol"), Some("data/list.is-empty" | "Data.List.is-empty")) && unit.get_str("classes") == Some("O")))
}
/// Build and admit a self-contained current-source epoch in a newly created directory.
pub fn build(ctx: &BootstrapContext, output: &Path, cargo_target: &Path) -> Result<PathBuf, String> {
    build_with_compiler(ctx, output, cargo_target, None)
}

/// Build and admit a current-source epoch, optionally reusing a prebuilt Seed compiler.
pub fn build_with_compiler(ctx: &BootstrapContext, output: &Path, cargo_target: &Path, prebuilt_compiler: Option<&Path>) -> Result<PathBuf, String> {
    let output = sys::resolve_path(output); let cargo_target = sys::resolve_path(cargo_target);
    if let Some(parent) = output.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    fs::create_dir(&output).map_err(|e| format!("new artifact directory {}: {e}", output.display()))?;
    let source_files = ctx.override_seed_sources.clone().map(Ok).unwrap_or_else(|| ctx.seed_sources(&ctx.root))?;
    let source_hash = bootstrap::source_hash(&source_files);
    let environment = BTreeMap::from([
        ("RUST_MIN_STACK".into(), "67108864".into()),
        ("CINCH_BASE".into(), output.join("base").to_string_lossy().into_owned()),
    ]);
    let mut commands = Vec::new();
    let mut execute = |command: Vec<String>, cwd: &Path, log: &Path| -> Result<(), String> {
        commands.push(json::obj([("command", Json::Array(command.iter().cloned().map(Json::Str).collect())), ("cwd", string(cwd)), ("log", string(log))]));
        let code = ctx.run_cmd(&command, cwd, log, false, Some(&environment))?;
        if code != 0 { return Err(format!("artifact producer exited {code}: {}\n{}", command.join(" "), bootstrap::failure_evidence(&[log]))); } Ok(())
    };
    let seed = bootstrap::seed_source_root(&ctx.root);
    let arg = |path: &Path| path.to_string_lossy().into_owned();
    if let Some(compiler) = prebuilt_compiler {
        let compiler = sys::resolve_path(compiler);
        fs::write(output.join("compiler-build.log"), format!("prebuilt compiler: {}\n", compiler.display())).map_err(|e| e.to_string())?;
        copy(&compiler, &output.join("cinch"))?;
    } else {
        execute(vec!["cargo".into(), "build".into(), "--locked".into(), "--release".into(), "--bin".into(), "cinch".into(), "--target-dir".into(), arg(&cargo_target)], &seed, &output.join("compiler-build.log"))?;
        copy(&cargo_target.join("release/cinch"), &output.join("cinch"))?;
    }
    let package_path = seed.join("prelude/package.toml");
    let package = toml::parse(&fs::read_to_string(&package_path).map_err(|e| e.to_string())?).map_err(|e| e.0)?;
    let mut sources = BTreeMap::new();
    for module in package.get("modules").and_then(Json::as_array).ok_or("base package has no modules")? {
        let path = module.get_str("path").ok_or("base module has no path")?; let name = module.get_str("name").unwrap_or_else(|| path.strip_suffix(".cinch").unwrap_or(path));
        let relative = format!("base/{path}"); let destination = output.join(&relative);
        copy(&package_path.parent().unwrap().join(path), &destination)?;
        sources.insert(name.to_owned(), json::obj([("path", Json::Str(relative)), ("sha256", hash(&destination)?)]));
    }
    copy(&package_path, &output.join("base/package.toml"))?;
    let roots = output.join("roots.json"); copy(&ctx.root.join("compiler/pins/library-object-roots.json"), &roots)?;
    let roots_doc = json::parse_unique(&fs::read_to_string(&roots).map_err(|e| e.to_string())?).map_err(|e| e.0)?;
    let base_mods: BTreeSet<String> = sources.keys().cloned().collect();
    let mut compiler_sources = BTreeMap::new();
    let comp_cinch_dir = ctx.root.join("compiler/cinch");
    if comp_cinch_dir.is_dir() {
        for path in sys::walk_files(&comp_cinch_dir).map_err(|e| format!("walk {}: {e}", comp_cinch_dir.display()))? {
            if path.extension().and_then(|s| s.to_str()) == Some("cinch") {
                if let Ok(bytes) = fs::read(&path) {
                    compiler_sources.insert(path.to_string_lossy().into_owned(), bytes);
                }
            }
        }
    }
    let comp_main = ctx.root.join("compiler/Main.cinch");
    if comp_main.is_file() {
        if let Ok(bytes) = fs::read(&comp_main) {
            compiler_sources.insert(comp_main.to_string_lossy().into_owned(), bytes);
        }
    }
    let library = output.join("library"); fs::create_dir(&library).map_err(|e| e.to_string())?;
    let entry = library.join("CinchBaseObject.cinch");
    let entry_bytes = bootstrap_objects::artifact_entry_for_roots(&roots_doc, &base_mods, &compiler_sources);
    fs::write(&entry, &entry_bytes).map_err(|e| e.to_string())?;
    execute(vec![arg(&output.join("cinch")), "emit-object".into(), arg(&entry), "--object-roots".into(), arg(&roots), "--interface-package-only".into(), "--interface-package-private".into(), "CinchBaseObject".into(), "--opt-level".into(), "2".into(), "-o".into(), arg(&output.join("library.o"))], &library, &output.join("object-build.log"))?;
    let current = ctx.override_seed_sources.clone().map(Ok).unwrap_or_else(|| ctx.seed_sources(&ctx.root))?;
    if bootstrap::source_hash(&current) != source_hash { return Err("compiler/base sources changed during the artifact build".into()); }
    let metadata = bootstrap_objects::packed_provider_metadata(&output.join("library.cpk"), &package)?;
    let runtime_sources = source_files.into_iter().filter(|(name, _)| name.starts_with("compiler/runtime/")).collect();
    let runtime_authority = crate::runtime_build::build_native_runtime(
        &ctx.root, &runtime_sources, &metadata, &output.join("libcinchruntime.a"),
    )?;
    let mut retained: BTreeSet<String> = ["cinch", "libcinchruntime.a", "library.o", "library.ll", "library.cpk", "base/package.toml", "roots.json", "library/CinchBaseObject.cinch", "compiler-build.log", "runtime-build.log", "object-build.log"].into_iter().map(str::to_owned).collect();
    for row in sources.values() { retained.insert(row.get_str("path").unwrap().into()); }
    let mut artifacts = BTreeMap::new(); for name in retained { artifacts.insert(name.clone(), hash(&output.join(name))?); }
    let receipt = json::obj([("schema", Json::Int(1)), ("kind", Json::Str("current-base-artifact".into())), ("host", ctx.host.clone()), ("target", metadata.get("target").cloned().ok_or("metadata has no target")?), ("runtime_abi", metadata.get("runtime_abi").cloned().ok_or("metadata has no runtime ABI")?), ("producer", json::obj([("compiler_sha256", artifacts["cinch"].clone()), ("source_sha256", Json::Str(source_hash.clone())), ("mode", Json::Str("fresh-embedded".into())), ("commands", Json::Array(commands)), ("builder_script_sha256", Json::Str(sha256::digest(include_bytes!("base_artifact.rs"))))])), ("runtime", json::obj([("runtime_abi", metadata.get("runtime_abi").unwrap().clone()), ("sha256", artifacts["libcinchruntime.a"].clone()), ("source_sha256", Json::Str(bootstrap::source_hash(&runtime_sources)))])), ("sources", Json::Object(sources.clone())), ("artifacts", Json::Object(artifacts))]);
    let mut receipt = receipt;
    receipt.as_object_mut().expect("provider receipt").get_mut("runtime")
        .and_then(Json::as_object_mut).expect("provider runtime")
        .insert("build".into(), runtime_authority.receipt().to_json());
    let path = output.join("provider.json"); bootstrap::write_json(&path, &receipt)?; bootstrap_objects::artifact_provider(ctx, &path)?;
    let string = sources
        .get("data/string")
        .or_else(|| sources.get("Data.String"))
        .ok_or("base has no data/string (or Data.String)")?;
    let string_bytes = fs::read(output.join(string.get_str("path").unwrap())).map_err(|e| e.to_string())?;
    bootstrap::write_json(&output.join("source-proof.json"), &json::obj([("compiler_source_sha256", Json::Str(source_hash)), ("string_sha256", string.get("sha256").unwrap().clone()), ("string_source_hash", Json::Str(content_hash(&string_bytes))), ("provider_receipt_sha256", hash(&path)?), ("source_shadow_used", Json::Bool(false))]))?;
    Ok(path)
}

pub fn cli(args: &[String]) -> Result<(), String> {
    let mut output = None; let mut cargo_target = None; let mut compiler = None; let mut iter = args.iter();
    while let Some(flag) = iter.next() { match flag.as_str() { "--output" => output = Some(PathBuf::from(iter.next().ok_or("--output requires a path")?)), "--cargo-target" => cargo_target = Some(PathBuf::from(iter.next().ok_or("--cargo-target requires a path")?)), "--compiler" => compiler = Some(PathBuf::from(iter.next().ok_or("--compiler requires a path")?)), "--help" | "-h" => { println!("Build an admitted fresh embedded current-base artifact\nUsage: build-base-artifact --output NEW_DIRECTORY [--cargo-target DIRECTORY] [--compiler PATH]"); return Ok(()); }, _ => return Err(format!("unknown argument: {flag}")) } }
    let cargo_target = match cargo_target { Some(p) => p, None if compiler.is_some() => PathBuf::from("."), None => return Err("--cargo-target is required".into()) };
    let path = build_with_compiler(&BootstrapContext::from_env(), &output.ok_or("--output is required")?, &cargo_target, compiler.as_deref())?; println!("{}", path.display()); Ok(())
}

#[derive(Debug)]
pub struct Stage3Artifacts {
    pub compiler: PathBuf,
    pub interfaces: PathBuf,
    pub objects: PathBuf,
    pub runtime: PathBuf,
    pub hashes: BTreeMap<PathBuf, String>,
}

/// Admit the exact source/provider epoch and every byte consumed by Stage3 tests.
pub fn stage3_artifacts(ctx: &BootstrapContext) -> Result<Stage3Artifacts, String> {
    let stage = ctx.build.join("stage3");
    let receipt = bootstrap::read_json(&stage.join("stage.json"));
    let inputs = receipt.get("inputs").ok_or("Stage3 frontend tests require the current checked compiler and library")?;
    let provider = inputs.get("library_provider").ok_or("Stage3 receipt has no library provider")?;
    let objects = stage.join("base-objects.json");
    let configuration = bootstrap::read_json(&objects);
    let selected = selected_provider(ctx, &configuration, provider)?;
    let library_matches = if provider.get_str("kind") == Some("current-base-artifact") {
        if ctx.library_artifact.is_none() {
            return Err("this Stage3 requires its explicit --library-artifact receipt".into());
        }
        provider == &ctx.runtime_provider()?.identity
    } else {
        ctx.library_artifact.is_none()
            && provider.get("producer") == Some(&bootstrap::read_json(&ctx.root.join("compiler/pins/library-provider.lock.json")))
            && provider.get("roots_sha256") == Some(&hash(&ctx.root.join("compiler/pins/library-object-roots.json"))?)
    };
    if inputs.get_str("source_sha256") != Some(bootstrap::source_hash(&ctx.compiler_sources(selected.runtime_artifact())?).as_str())
        || inputs.get_i64("built_by_stage") != Some(2)
        || inputs.get_i64("protocol") != Some(bootstrap::PROTOCOL)
        || inputs.get("host") != Some(&ctx.host)
        || !bootstrap::cached(&stage, inputs)
        || !library_matches
    {
        return Err("Stage3 frontend tests require the current checked compiler and library".into());
    }
    let compiler = stage.join("cinch");
    let interfaces = stage.join("base.cpk");
    let object = PathBuf::from(configuration.get_str("object").ok_or("Stage3 configuration has no object")?);
    let metadata = PathBuf::from(configuration.get_str("metadata").ok_or("Stage3 configuration has no metadata")?);
    let runtime = selected.runtime_archive().to_path_buf();
    let mut hashes = BTreeMap::new();
    for (name, digest) in provider.get("artifacts").and_then(Json::as_object).ok_or("Stage3 provider has no artifact digests")? {
        hashes.insert(runtime.parent().unwrap().join(name), digest.as_str().ok_or("invalid Stage3 artifact digest")?.to_owned());
    }
    for (path, digest) in [
        (ctx.build.join("stage2/cinch"), inputs.get_str("builder_sha256")),
        (compiler.clone(), receipt.get_str("executable_sha256")),
        (interfaces.clone(), inputs.get_str("interface_set_sha256")),
        (objects.clone(), inputs.get_str("object_configuration_sha256")),
        (object, configuration.get_str("object_sha256")),
        (metadata, configuration.get_str("metadata_sha256")),
        (runtime.clone(), inputs.get_str("runtime_archive_sha256")),
    ] {
        hashes.insert(path, digest.ok_or("Stage3 receipt has an incomplete digest set")?.to_owned());
    }
    for (key, path) in [("interface_package_sha256", &interfaces), ("packed_object_configuration_sha256", &objects)] {
        if let Some(digest) = inputs.get_str(key) { hashes.insert(path.clone(), digest.into()); }
    }
    if inputs.get_str("builder_sha256") != receipt.get_str("executable_sha256")
        || hashes.iter().any(|(path, digest)| sha256::file_hash(path).ok().as_deref() != Some(digest.as_str()))
    {
        return Err("Stage3 frontend test artifacts changed".into());
    }
    Ok(Stage3Artifacts { compiler, interfaces, objects, runtime, hashes })
}

pub struct AdmittedSelectedProvider {
    provider: crate::bootstrap::ProviderInfo,
    runtime_artifact: Option<crate::runtime_build::RuntimeArtifactAuthority>,
}

impl AdmittedSelectedProvider {
    pub fn provider(&self) -> &crate::bootstrap::ProviderInfo { &self.provider }
    pub fn runtime_archive(&self) -> &Path { &self.provider.runtime }
    pub fn identity(&self) -> &Json { &self.provider.identity }
    pub fn configuration(&self) -> &Json { &self.provider.configuration }
    pub fn runtime_artifact(&self) -> Option<&crate::runtime_build::RuntimeArtifactAuthority> {
        self.runtime_artifact.as_ref()
    }
}

/// Re-admit the immutable producer named by a selected stage, not today's source epoch.
/// Configuration metadata may be the stage's byte-identical packed-package copy.
pub fn selected_provider(
    ctx: &BootstrapContext,
    configuration: &Json,
    identity: &Json,
) -> Result<AdmittedSelectedProvider, String> {
    let object = PathBuf::from(configuration.get_str("object").ok_or("selected configuration has no object")?);
    let directory = object.parent().ok_or("selected object has no provider directory")?;
    let provider = match identity.get_str("kind") {
        Some("current-base-artifact") => {
            let receipt = ctx.library_artifact.clone().unwrap_or_else(|| directory.join("provider.json"));
            bootstrap_objects::selected_artifact_provider(ctx, &receipt, identity)?
        }
        None => bootstrap_objects::selected_pinned_provider(directory, identity)?,
        Some(_) => return Err("unsupported selected provider kind".into()),
    };
    let metadata = configuration.get_str("metadata").ok_or("selected configuration has no metadata")?;
    let mut expected = provider.configuration.clone();
    expected.as_object_mut().ok_or("invalid provider configuration")?
        .insert("metadata".into(), Json::Str(metadata.into()));
    if let Some(archive) = configuration.get_str("runtime_archive") {
        if Path::new(archive) != provider.runtime {
            return Err("runtime archive selection differs from the admitted producer".into());
        }
        expected.as_object_mut().expect("provider configuration")
            .insert("runtime_archive".into(), Json::Str(archive.into()));
    }
    if *configuration != expected
        || sha256::file_hash(Path::new(metadata)).ok().as_deref() != expected.get_str("metadata_sha256")
    {
        return Err("object configuration differs from the selected provider epoch".into());
    }
    let runtime_artifact = crate::runtime_build::validate_selected_provider_runtime(
        &provider.identity, &provider.configuration, &provider.runtime,
    )?;
    Ok(AdmittedSelectedProvider { provider, runtime_artifact })
}

#[derive(Debug, PartialEq, Eq)]
pub struct LibraryIr {
    pub path: PathBuf,
    pub sha256: String,
}

/// Authenticate provider LLVM against both its retained receipt and packed object ABI.
pub fn library_ir(provider: &crate::bootstrap::ProviderInfo) -> Result<LibraryIr, String> {
    let directory = provider.object.parent().ok_or("invalid provider object path")?;
    let path = sys::resolve_path(&directory.join("library.ll"));
    let expected = provider.identity.get("artifacts").and_then(|a| a.get_str("library.ll"))
        .filter(|digest| sys::is_hex_len(digest, 64)).ok_or("selected provider has no valid LLVM digest")?;
    let bytes = fs::read(&path).map_err(|e| format!("read selected library LLVM {}: {e}", path.display()))?;
    if sha256::digest(&bytes) != expected {
        return Err("selected library LLVM differs from its receipt".into());
    }
    let package = fs::read(&provider.interface_package).map_err(|e| format!("read selected provider package: {e}"))?;
    let metadata = crate::pack_interfaces::PackedInterfaces::parse(&package)?.metadata()?;
    if metadata.get_str("ir_content_hash") != Some(content_hash(&bytes).as_str()) {
        return Err("selected library LLVM differs from its object ABI".into());
    }
    Ok(LibraryIr { path, sha256: expected.into() })
}
