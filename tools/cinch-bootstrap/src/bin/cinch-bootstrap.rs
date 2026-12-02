//! Pure-std replacement for tooling/bootstrap.py (+ helper utilities for shell/Rust tests).
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cinch_bootstrap::bootstrap::{self, BootstrapContext, DEV_SHARDS};
use cinch_bootstrap::build_slots;
use cinch_bootstrap::json::Json;
use cinch_bootstrap::pack_interfaces::{self, PackedInterfaces};
use cinch_bootstrap::stdlib_closure;
use cinch_bootstrap::sys;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(first) = args.first().map(String::as_str) {
        match first {
            "stdlib-closure" => return run_stdlib_closure(&args[1..]),
            "collect-sources" => return run_collect_sources(&args[1..]),
            "inspect-package" => return run_inspect_package(&args[1..]),
            "pack-interfaces" => return run_pack_interfaces(&args[1..]),
            "set-opt-iface-hash" => return run_set_opt_iface_hash(&args[1..]),
            _ => {}
        }
    }
    match run_main(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("bootstrap: {msg}");
            ExitCode::from(1)
        }
    }
}

fn run_stdlib_closure(args: &[String]) -> ExitCode {
    if args.len() != 1 {
        eprintln!("usage: cinch-bootstrap stdlib-closure <dest-dir>");
        return ExitCode::from(2);
    }
    let root = sys::find_repo_root();
    let dest = PathBuf::from(&args[0]);
    let res = (|| -> Result<(), String> {
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for entry in fs::read_dir(&dest).map_err(|e| format!("read {}: {e}", dest.display()))? {
            let entry = entry.map_err(|e| format!("read_dir: {e}"))?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("cinch") && path.is_file() {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                files.insert(name, fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?);
            }
        }
        for m in ["Lex", "Scan", "Parse", "Json", "Builder", "StringBuilder", "Fnv"] {
            let p = root.join(format!("seed/prelude/Text/{m}.cinch"));
            files.insert(
                format!("Text.{m}.cinch"),
                fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?,
            );
        }
        for m in ["Data.Array", "Data.Bytes.Word"] {
            let p = root.join(format!("seed/prelude/{}.cinch", m.replace('.', "/")));
            files.insert(
                format!("{m}.cinch"),
                fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?,
            );
        }
        let resolved = stdlib_closure::resolve_stdlib_closure(&root, &files)?;
        for (name, data) in resolved {
            let out = dest.join(&name);
            if !out.exists() {
                fs::write(&out, data).map_err(|e| format!("write {}: {e}", out.display()))?;
            }
        }
        Ok(())
    })();
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bootstrap stdlib-closure: {e}");
            ExitCode::from(1)
        }
    }
}

fn run_collect_sources(args: &[String]) -> ExitCode {
    let mut ctx = BootstrapContext::from_env();
    if let Some(root_arg) = args.first() {
        ctx.root = PathBuf::from(root_arg);
    }
    match ctx.collect_compiler_sources(None) {
        Ok(sources) => {
            let mut map = BTreeMap::new();
            for (name, data) in sources {
                let text = match String::from_utf8(data) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("bootstrap collect-sources: non-UTF8 source {name}: {e}");
                        return ExitCode::from(1);
                    }
                };
                map.insert(name, Json::Str(text));
            }
            println!("{}", Json::Object(map).to_canonical());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("bootstrap collect-sources: {e}");
            ExitCode::from(1)
        }
    }
}

fn run_inspect_package(args: &[String]) -> ExitCode {
    if args.len() < 2 {
        eprintln!("usage: cinch-bootstrap inspect-package <cpk-path> <metadata|editable|module> [arg]");
        return ExitCode::from(2);
    }
    let path = Path::new(&args[0]);
    let mode = args[1].as_str();
    let arg = args.get(2).map(String::as_str);
    let res = (|| -> Result<Vec<u8>, String> {
        let data = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let mut pkg = PackedInterfaces::parse(&data)?;
        let doc = if mode == "module" {
            let target = arg.ok_or("inspect-package module requires a module name")?;
            let docs = pkg.documents()?;
            let mut matches: Vec<Json> = docs
                .into_iter()
                .filter(|(name, _, _)| name == target)
                .map(|(_, _, doc)| doc)
                .collect();
            if matches.len() != 1 {
                return Err(format!("expected 1 document for module {target}, found {}", matches.len()));
            }
            matches.pop().unwrap()
        } else {
            if mode == "editable" {
                let contracts = Path::new(arg.ok_or("inspect-package editable requires contracts dir")?);
                fs::create_dir_all(contracts)
                    .map_err(|e| format!("create {}: {e}", contracts.display()))?;
                for (name, _, doc) in pkg.documents()? {
                    fs::write(
                        contracts.join(format!("{name}.cinchif")),
                        pack_interfaces::canonical(&doc),
                    )
                    .map_err(|e| format!("write {name}.cinchif: {e}"))?;
                }
            }
            pkg.full_metadata()?
        };
        Ok(pack_interfaces::canonical(&doc))
    })();
    match res {
        Ok(bytes) => {
            let _ = std::io::stdout().write_all(&bytes);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("bootstrap inspect-package: {e}");
            ExitCode::from(1)
        }
    }
}

fn run_pack_interfaces(args: &[String]) -> ExitCode {
    let mut positional = Vec::new();
    let mut objects: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--objects" {
            i += 1;
            if i >= args.len() {
                eprintln!("pack-interfaces: --objects requires a path");
                return ExitCode::from(2);
            }
            objects = Some(PathBuf::from(&args[i]));
        } else {
            positional.push(args[i].clone());
        }
        i += 1;
    }
    if positional.len() != 2 {
        eprintln!("usage: cinch-bootstrap pack-interfaces <inputs> <output> [--objects <objects.json>]");
        return ExitCode::from(2);
    }
    let res = (|| -> Result<(), String> {
        let rows = pack_interfaces::read_manifest(Path::new(&positional[0]))?;
        let meta = match objects {
            Some(ref p) => Some(pack_interfaces::read_abi(p)?.1),
            None => None,
        };
        let bytes = pack_interfaces::pack(&rows, meta.as_ref())?;
        pack_interfaces::publish(Path::new(&positional[1]), &bytes)?;
        Ok(())
    })();
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pack-interfaces: {e}");
            ExitCode::from(1)
        }
    }
}

fn run_set_opt_iface_hash(args: &[String]) -> ExitCode {
    if args.len() != 3 {
        eprintln!("usage: cinch-bootstrap set-opt-iface-hash <cpk-path> <module> <new-hash>");
        return ExitCode::from(2);
    }
    let path = Path::new(&args[0]);
    let module = &args[1];
    let new_hash = &args[2];
    let res = (|| -> Result<(), String> {
        let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let mut pkg = PackedInterfaces::parse(&bytes)?;
        let docs = pkg.documents()?;
        let mut meta = pkg.metadata()?;
        let opt_entry = meta
            .as_object_mut()
            .and_then(|m| m.get_mut("optimisations"))
            .and_then(|o| o.as_object_mut())
            .and_then(|o| o.get_mut(module))
            .and_then(|e| e.as_object_mut())
            .ok_or_else(|| format!("optimisations entry for {module} not found"))?;
        opt_entry.insert("iface_hash".into(), Json::Str(new_hash.clone()));
        let repacked = pack_interfaces::pack(&docs, Some(&meta))?;
        pack_interfaces::publish(path, &repacked)?;
        Ok(())
    })();
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("set-opt-iface-hash: {e}");
            ExitCode::from(1)
        }
    }
}

fn print_help() {
    println!(
        "usage: cinch-bootstrap [options] <command>\n\n\
         commands: build, smoke, check, status, pins, hydrate, clean\n\n\
         options:\n  \
           --from DIR               hydrate: prebuilt bootstrap tree\n  \
           --stage {{0,1,2,3}}        stage to build or smoke (default: 1)\n  \
           -j, --jobs N             parallel clang shard jobs\n  \
           --dev                    development build (no PGO, stable {DEV_SHARDS} shards, object cache)\n  \
           --shards N               shard count (CINCH_BOOTSTRAP_SHARDS)\n  \
           --pgo / --no-pgo         enable or disable PGO\n  \
           --pgo-seed               also link Stage 1 with PGO\n  \
           --library-artifact PATH  verified current-source base receipt for stages 2/3\n  \
           --all                    clean: remove entire bootstrap build directory"
    );
}

fn run_main(args: &[String]) -> Result<(), String> {
    let mut command: Option<String> = None;
    let mut prebuilt: Option<PathBuf> = None;
    let mut stage: u32 = 1;
    let mut jobs_flag: Option<i64> = None;
    let mut dev = false;
    let mut shards_flag: Option<i64> = None;
    let mut pgo_flag: Option<bool> = None;
    let mut pgo_seed_flag = false;
    let mut library_artifact: Option<PathBuf> = None;
    let mut clean_all = false;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            "--from" => {
                i += 1;
                prebuilt = Some(PathBuf::from(args.get(i).ok_or("--from requires a directory")?));
            }
            "--stage" => {
                i += 1;
                let v: u32 = args
                    .get(i)
                    .ok_or("--stage requires a value")?
                    .parse()
                    .map_err(|_| "--stage must be 0, 1, 2, or 3")?;
                if v > 3 {
                    return Err("--stage must be 0, 1, 2, or 3".into());
                }
                stage = v;
            }
            "-j" | "--jobs" => {
                i += 1;
                let v: i64 = args
                    .get(i)
                    .ok_or("--jobs requires a value")?
                    .parse()
                    .map_err(|_| "--jobs (or CINCH_BOOTSTRAP_JOBS) must be a positive integer")?;
                jobs_flag = Some(v);
            }
            "--dev" => dev = true,
            "--shards" => {
                i += 1;
                let v: i64 = args
                    .get(i)
                    .ok_or("--shards requires a value")?
                    .parse()
                    .map_err(|_| "--shards must be an integer")?;
                shards_flag = Some(v);
            }
            "--pgo" => pgo_flag = Some(true),
            "--no-pgo" => pgo_flag = Some(false),
            "--pgo-seed" => pgo_seed_flag = true,
            "--library-artifact" => {
                i += 1;
                library_artifact = Some(PathBuf::from(
                    args.get(i).ok_or("--library-artifact requires a path")?,
                ));
            }
            "--all" => clean_all = true,
            s if s.starts_with("--from=") => {
                prebuilt = Some(PathBuf::from(&s["--from=".len()..]));
            }
            s if s.starts_with("--stage=") => {
                let v: u32 = s["--stage=".len()..]
                    .parse()
                    .map_err(|_| "--stage must be 0, 1, 2, or 3")?;
                if v > 3 {
                    return Err("--stage must be 0, 1, 2, or 3".into());
                }
                stage = v;
            }
            s if s.starts_with("--jobs=") => {
                let v: i64 = s["--jobs=".len()..]
                    .parse()
                    .map_err(|_| "--jobs (or CINCH_BOOTSTRAP_JOBS) must be a positive integer")?;
                jobs_flag = Some(v);
            }
            s if s.starts_with("-j") && s.len() > 2 => {
                let v: i64 = s[2..]
                    .parse()
                    .map_err(|_| "--jobs (or CINCH_BOOTSTRAP_JOBS) must be a positive integer")?;
                jobs_flag = Some(v);
            }
            s if s.starts_with("--shards=") => {
                let v: i64 = s["--shards=".len()..]
                    .parse()
                    .map_err(|_| "--shards must be an integer")?;
                shards_flag = Some(v);
            }
            s if s.starts_with("--library-artifact=") => {
                library_artifact = Some(PathBuf::from(&s["--library-artifact=".len()..]));
            }
            s if s.starts_with('-') => {
                return Err(format!("unrecognized option: {s}"));
            }
            cmd => {
                if command.is_some() {
                    return Err(format!("unexpected extra argument: {cmd}"));
                }
                command = Some(cmd.to_string());
            }
        }
        i += 1;
    }

    let cmd = command.ok_or("missing command (expected build, smoke, check, status, pins, hydrate, or clean)")?;
    if !matches!(
        cmd.as_str(),
        "build" | "smoke" | "check" | "status" | "pins" | "hydrate" | "clean"
    ) {
        return Err(format!("unsupported command: {cmd}"));
    }

    let mut ctx = BootstrapContext::from_env();
    ctx.library_artifact = library_artifact.as_deref().map(sys::resolve_path);
    ctx.jobs = bootstrap::resolve_jobs(jobs_flag)?;
    ctx.pgo = bootstrap::resolve_pgo(pgo_flag)?;
    let env_pgo_seed = env::var("CINCH_BOOTSTRAP_PGO_SEED")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    ctx.pgo_seed =
        pgo_seed_flag || matches!(env_pgo_seed.as_str(), "1" | "yes" | "on" | "true");

    let requested_shards: Option<i64> = match shards_flag {
        Some(v) => Some(v),
        None => match env::var("CINCH_BOOTSTRAP_SHARDS") {
            Ok(s) if !s.is_empty() => Some(
                s.parse::<i64>()
                    .map_err(|_| "CINCH_BOOTSTRAP_SHARDS must be an integer")?,
            ),
            _ => None,
        },
    };
    let mut shards_val: i64 = requested_shards.unwrap_or(ctx.jobs as i64);
    ctx.stable_shards = env::var("CINCH_SHARD_PARTITION").ok().as_deref() == Some("stable");
    if dev {
        if pgo_flag == Some(true) {
            return Err("--dev builds without a profile; drop --pgo".into());
        }
        ctx.pgo = false;
        ctx.stable_shards = true;
        shards_val = requested_shards.unwrap_or(DEV_SHARDS as i64);
        if env::var("CINCH_SHARD_CACHE").map_or(true, |s| s.is_empty()) {
            env::set_var("CINCH_SHARD_CACHE", ctx.build.join("shard-cache"));
        }
    }
    if !(1..=4096).contains(&shards_val) || (ctx.stable_shards && shards_val < 2) {
        return Err("--shards must be between 1 and 4096, and at least 2 for a stable partition".into());
    }
    ctx.shards = shards_val as usize;

    bootstrap::environment()?;
    fs::create_dir_all(&ctx.build)
        .map_err(|e| format!("create {}: {e}", ctx.build.display()))?;

    let _stage_lock = if cmd != "status" {
        build_slots::hold(&format!("{cmd} stage{stage} {}", ctx.build.display()))?;
        let lock = bootstrap::lock_bootstrap_tree(&ctx.build)?;
        if !matches!(cmd.as_str(), "pins" | "hydrate" | "clean") {
            let candidate = ctx.runtime_provider()?;
            let selected = cinch_bootstrap::base_artifact::selected_provider(
                &ctx, &candidate.configuration, &candidate.identity,
            )?;
            ctx.frozen_sources = Some(ctx.collect_compiler_sources(selected.runtime_artifact())?);
        }
        Some(lock)
    } else {
        None
    };

    match cmd.as_str() {
        "build" => {
            ctx.build_stage(stage)?;
        }
        "pins" => {
            ctx.build_pins()?;
        }
        "hydrate" => {
            let from = prebuilt.ok_or("hydrate needs --from DIR")?;
            ctx.hydrate(&sys::resolve_path(&from))?;
        }
        "smoke" => {
            let compiler = ctx.build_stage(stage)?;
            ctx.smoke(stage, &compiler)?;
        }
        "check" => {
            ctx.check_fixed_point()?;
        }
        "clean" => {
            ctx.clean(clean_all)?;
        }
        "status" => {
            ctx.status()?;
        }
        _ => unreachable!(),
    }
    Ok(())
}
