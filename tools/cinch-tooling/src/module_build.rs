//! Thin CLI wrapper around `cinch_bootstrap::module_build` for `tooling/module-build.sh`.
use crate::*;
pub use cinch_bootstrap::module_build::{
    delta_of, diff_passes, fnv_decimal, merge_manifest, module_graph, Base, Graph, PassOptions,
    PassSummary,
};
use cinch_bootstrap::{
    base_artifact, sha256, stage_targets,
    bootstrap::{self, BootstrapContext},
    module_build,
    shard_ir::ObjectCache,
    sys,
};
use std::{
    fs,
    path::Path,
    sync::Arc,
    time::Instant,
};

// A trusted, completed ladder can supply the native base in place. Check its
// receipt and the lane's pins before using its absolute object paths.
fn ladder_provider(ctx: &BootstrapContext, stage: &Path) -> Result<base_artifact::AdmittedSelectedProvider> {
    stage_targets::selected_stage_inputs(ctx, 3, stage, &stage.join("cinch"))?;
    let receipt = read(&stage.join("stage.json"))?;
    let identity = receipt.get("inputs").and_then(|i| i.get("library_provider"))
        .ok_or("stage 3 has no provider identity")?;
    let roots = ctx.root.join("compiler/pins/library-object-roots.json");
    if identity.get("host") != Some(&ctx.host)
        || identity.get("producer") != Some(&ctx.library_provider_lock()?)
        || identity.get_str("roots_sha256") != Some(&io(sha256::file_hash(&roots))?)
    {
        return Err("ladder host or library pins differ from this lane; use a matching ladder or an ordinary module build".into());
    }
    let config = read(&stage.join("base-objects.json"))?;
    base_artifact::selected_provider(ctx, &config, identity)
}

pub fn main(argv: &[String]) -> Result<i32> {
    let mut args = Args::new(argv);
    if args.flag("--help") {
        println!(
            "module-build [--builder CINCH|auto | --from-ladder DIR] [--out DIR] [-j N] [--opt-level 0..3] \
             [--target TRIPLE] [--base-object PATH] [--base-interfaces PATH] [--runtime-archive PATH] \
             [--skip-link] [--link-arg ARG] [--library-artifact PATH] [--no-shared-cache] [--keep-inputs] [--fixpoint]"
        );
        return Ok(0);
    }
    let fixpoint = args.flag("--fixpoint");
    let no_shared_cache = args.flag("--no-shared-cache");
    let skip_link = args.flag("--skip-link");
    let builder_spec = args.value("--builder")?;
    let ladder = args.value("--from-ladder")?.map(abs);
    let out_opt = args.value("--out")?.map(abs);
    let target_triple = args.value("--target")?;
    let base_object = args.value("--base-object")?.map(abs);
    let base_interfaces = args.value("--base-interfaces")?.map(abs);
    let runtime_archive = args.value("--runtime-archive")?.map(abs);
    let link_arg = args.value("--link-arg")?;
    let library_artifact = args.value("--library-artifact")?.map(abs);
    let jobs = args
        .value("-j")?
        .or(args.value("--jobs")?)
        .map(|v| v.parse::<usize>().map_err(|e| e.to_string()))
        .transpose()?
        .unwrap_or_else(sys::cpu_count);
    if ladder.is_some() && (fixpoint || builder_spec.is_some() || target_triple.is_some()
        || base_object.is_some() || base_interfaces.is_some() || runtime_archive.is_some()
        || library_artifact.is_some() || link_arg.is_some())
    {
        return Err("--from-ladder is for native development links with the ladder's builder and base".into());
    }
    let opt = args.usize("--opt-level", if fixpoint { 2 } else { 1 })?;
    let keep = args.flag("--keep-inputs");
    args.finish()?;
    if jobs == 0 || opt > 3 {
        return Err("jobs must be positive and opt-level must be 0..3".into());
    }

    let started = Instant::now();
    let mut ctx = BootstrapContext::from_env();
    ctx.library_artifact = library_artifact;
    ctx.shared_cache = if no_shared_cache {
        None
    } else {
        bootstrap::resolve_shared_cache()
    };
    if ladder.is_none() {
        ctx.hydrate_from_shared_cache()?;
    }

    let out = out_opt.unwrap_or_else(|| ctx.root.join("build/modules"));
    let stage = ladder.as_ref().map(|dir| dir.join("stage3"));
    let compiler = if let Some(dir) = &stage {
        if out.starts_with(dir.parent().unwrap()) {
            return Err("use a writable --out outside the source ladder".into());
        }
        dir.join("cinch")
    } else {
        ctx.resolve_seed_stage3(builder_spec.as_deref().unwrap_or("auto"))?
    };
    io(fs::create_dir_all(&out))?;

    let mut environment = bootstrap::environment()?;
    let clang = std::env::var("CINCH_CLANG")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            sys::which("clang")
                .map(|p| path(&p))
                .unwrap_or_else(|| "clang".into())
        });
    let clang_path = sys::which(&clang).unwrap_or_else(|| abs(&clang));
    environment.insert(
        "PATH".into(),
        format!(
            "{}:{}",
            clang_path.parent().unwrap_or(Path::new(".")).display(),
            std::env::var("PATH").unwrap_or_default()
        ),
    );

    let explicit_base =
        target_triple.is_some() || (base_object.is_some() && base_interfaces.is_some());
    let (selected, base, graph) = if explicit_base {
        let obj = base_object
            .as_deref()
            .ok_or("explicit base mode requires --base-object PATH (target base.o)")?;
        let cpk = base_interfaces
            .as_deref()
            .ok_or("explicit base mode requires --base-interfaces PATH (target base.cpk)")?;
        let rt = runtime_archive
            .as_deref()
            .unwrap_or_else(|| Path::new(""));
        if !skip_link && rt.as_os_str().is_empty() {
            return Err("explicit base mode without --skip-link requires --runtime-archive PATH".into());
        }
        let triple = match target_triple {
            Some(ref t) => t.clone(),
            None => {
                let bytes = io(fs::read(cpk))?;
                let mut packed = cinch_bootstrap::pack_interfaces::PackedInterfaces::parse(&bytes)?;
                let meta = packed.metadata()?;
                meta.get_str("target")
                    .ok_or("base interfaces metadata missing target")?
                    .to_owned()
            }
        };
        let base = Base::from_files(&triple, cpk, obj, rt, &out, &clang)?;
        let mut sources =
            ctx.collect_compiler_sources_for_target(None, target_triple.as_deref())?;
        sources.retain(|k, _| {
            let mod_name = k.strip_suffix(".cinch").unwrap_or(k);
            !base.rows.contains_key(mod_name)
        });
        let graph = module_graph(sources)?;
        (None, base, graph)
    } else {
        let selected = if let Some(dir) = &stage {
            ladder_provider(&ctx, dir)?
        } else {
            let candidate = ctx.runtime_provider()?;
            base_artifact::selected_provider(&ctx, &candidate.configuration, &candidate.identity)?
        };
        let base = Base::from_provider(selected.provider(), &out, &clang)?;
        let graph = module_graph(ctx.collect_compiler_sources_for_target(
            selected.runtime_artifact(),
            target_triple.as_deref(),
        )?)?;
        (Some(selected), base, graph)
    };
    let _ = &selected;
    let mut clang_flags: Vec<String> = Vec::new();
    if let Some(ref triple) = target_triple {
        clang_flags.extend(["-target".into(), triple.clone()]);
    }
    let mut link_flags: Vec<String> = Vec::new();
    if let Some(arg) = link_arg {
        link_flags.push(arg);
    }
    let obj_cache_dir = ctx
        .shared_cache
        .as_ref()
        .map(|c| c.join("shard-cache"))
        .unwrap_or_else(|| out.join("object-cache"));
    let cache = Arc::new(ObjectCache::new(obj_cache_dir, &clang)?);
    let shared_cache = ctx.shared_cache.as_deref();

    if fixpoint {
        println!(
            "module-build --fixpoint: pass 1 using {} ({jobs} jobs, -O{opt})",
            compiler.display()
        );
        let pass1_dir = out.join("pass1");
        let pass1 = module_build::run_pass(
            &ctx,
            &compiler,
            &pass1_dir,
            &environment,
            &base,
            &graph,
            cache.clone(),
            shared_cache,
            &PassOptions {
                jobs,
                opt,
                keep,
                publish_interfaces: true,
                clang: clang.clone(),
                clang_flags: Vec::new(),
                output_bin: None,
                prebuilt_stage: None,
                extra_roots: Vec::new(),
                compare_modules: None,
                compare_main_ir: None,
                target_triple: None,
                skip_link: false,
                link_flags: Vec::new(),
            },
        )?;
        println!(
            "pass 1: {} compiled, {} reused ({} shared), {} objects compiled, {} reused in {:.1} s",
            pass1.compiled,
            pass1.reused,
            pass1.shared_reused,
            pass1.objects_compiled,
            pass1.objects_reused,
            pass1.seconds
        );

        let pass2_dir = out.join("pass2");
        let pass2 = module_build::run_pass(
            &ctx,
            &pass1.executable,
            &pass2_dir,
            &environment,
            &base,
            &graph,
            cache.clone(),
            shared_cache,
            &PassOptions {
                jobs,
                opt,
                keep,
                publish_interfaces: true,
                clang: clang.clone(),
                clang_flags: Vec::new(),
                output_bin: None,
                prebuilt_stage: None,
                extra_roots: vec![pass1_dir.join("discovered-roots.json")],
                compare_modules: None,
                compare_main_ir: None,
                target_triple: None,
                skip_link: false,
                link_flags: Vec::new(),
            },
        )?;
        println!(
            "pass 2: {} compiled, {} reused ({} shared), {} objects compiled, {} reused in {:.1} s",
            pass2.compiled,
            pass2.reused,
            pass2.shared_reused,
            pass2.objects_compiled,
            pass2.objects_reused,
            pass2.seconds
        );

        let mut diffs = diff_passes(&pass1, &pass2);
        let final_pass = if diffs.is_empty() {
            pass2
        } else {
            println!(
                "module-build --fixpoint: {} module(s) changed from N-1 seed ({}); running convergence pass 3",
                diffs.len(),
                diffs.iter().take(5).cloned().collect::<Vec<_>>().join(", ")
            );
            let pass3_dir = out.join("pass3");
            let pass3 = module_build::run_pass(
                &ctx,
                &pass2.executable,
                &pass3_dir,
                &environment,
                &base,
                &graph,
                cache.clone(),
                shared_cache,
                &PassOptions {
                    jobs,
                    opt,
                    keep,
                    publish_interfaces: true,
                    clang: clang.clone(),
                    clang_flags: Vec::new(),
                    output_bin: None,
                    prebuilt_stage: None,
                    extra_roots: vec![
                        pass1_dir.join("discovered-roots.json"),
                        pass2_dir.join("discovered-roots.json"),
                    ],
                    compare_modules: Some(pass2.module_digests.clone()),
                    compare_main_ir: Some(pass2.main_ll_sha256.clone()),
                    target_triple: None,
                    skip_link: true,
                    link_flags: Vec::new(),
                },
            )?;
            println!(
                "pass 3: {} compiled, {} reused ({} shared), {} objects compiled, {} reused in {:.1} s",
                pass3.compiled,
                pass3.reused,
                pass3.shared_reused,
                pass3.objects_compiled,
                pass3.objects_reused,
                pass3.seconds
            );
            diffs = diff_passes(&pass2, &pass3);
            if !diffs.is_empty() {
                return Err(format!(
                    "per-module fixed point failed after convergence pass: {}",
                    diffs.join(", ")
                ));
            }
            // Pass 3 verified every module IR, interface, and main.ll hash
            // matches Pass 2 byte-for-byte, so pass2's linked binary is
            // already the exact fixed-point executable.
            pass2
        };

        let out_bin = out.join("cinch");
        io(sys::copy_preserving_meta(&final_pass.executable, &out_bin))?;
        ctx.smoke(3, &out_bin)?;
        println!(
            "module-build --fixpoint: all {} modules reached a byte-for-byte fixed point in {:.1} s: {}",
            final_pass.module_digests.len(),
            started.elapsed().as_secs_f64(),
            out_bin.display()
        );
    } else {
        let summary = module_build::run_pass(
            &ctx,
            &compiler,
            &out,
            &environment,
            &base,
            &graph,
            cache,
            shared_cache,
            &PassOptions {
                jobs,
                opt,
                keep,
                publish_interfaces: stage.is_some(),
                clang,
                clang_flags,
                output_bin: None,
                prebuilt_stage: stage,
                extra_roots: ladder.iter().map(|dir| dir.join("stage2/discovered-roots.json")).collect(),
                compare_modules: None,
                compare_main_ir: None,
                target_triple,
                skip_link,
                link_flags,
            },
        )?;
        println!(
            "module build: {} modules compiled and {} reused ({} shared), {} objects compiled and {} reused, {:.1} s: {}",
            summary.compiled,
            summary.reused,
            summary.shared_reused,
            summary.objects_compiled,
            summary.objects_reused,
            started.elapsed().as_secs_f64(),
            summary.executable.display()
        );
    }

    if ladder.is_none() {
        ctx.publish_to_shared_cache()?;
    }
    Ok(0)
}
