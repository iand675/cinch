//! End-to-end integration test for Salsa-style query-driven incremental compilation
//! (`Cinch.Query.Compiler` + `Cinch.Query.ItemTree` + `Cinch.Query.Db` + `Cinch.LoweringScope`).
//!
//! Runs the real Cinch parser (`Cinch.Parse.parse-program`), span-free `ItemTree` /
//! `BodyMap` / `SourceMap` firewall (`Cinch.Query.ItemTree.project-module`), and
//! Salsa red-green query engine (`Cinch.Query.Compiler`) across two modules `A` and `B`
//! (`B` depends on `A`), proving:
//!   1. Whitespace/comment edits in `A` cut off early -> 0 re-checks, 0 re-emissions in `B`.
//!   2. Opaque function body edits in `A` (`VisOpaque` `DFun`) change `BodyMap(A)` while
//!      leaving `ItemTree(A)` unchanged -> `A` re-checks, `B` verifies GREEN with
//!      ZERO re-checks and ZERO re-emissions under `LoweringLocal`.
//!   3. `VisTransparent` (`spec` / `DSig`) edits in `A` change `ItemTree(A)` ->
//!      `B` MUST re-check and re-emit (never weakening proofs/specs/signatures).
//!   4. `LoweringWhole` depends on `QSourceFile A`, so opaque body edits in `A`
//!      re-emit `B` under `LoweringWhole` while `LoweringLocal` stays 100% cached.

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;

mod common;
use common::drive_with_profile;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn project(tag: &str, main_src: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_salsa_compiler_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");

    let root = repo_root();
    let compiler_dir = root.join("compiler");
    let prelude_text = root.join("seed/prelude/Text");

    for m in ["Lex", "Scan", "Parse", "Json", "Builder", "StringBuilder"] {
        let src = prelude_text.join(format!("{m}.cinch"));
        if src.exists() {
            std::fs::copy(&src, dir.join(format!("Text.{m}.cinch")))
                .unwrap_or_else(|e| panic!("copy Text.{m}.cinch: {e}"));
        }
    }

    // Minimal Cinch.Host stub for Cinch.Target
    std::fs::create_dir_all(dir.join("cinch")).expect("create cinch module directory");
    std::fs::write(
        dir.join("cinch/host.cinch"),
        common::cinch_corpus::source("salsa_compiler", "n"),
    )
    .expect("write cinch/host.cinch");
    std::fs::write(
        dir.join("cinch/epoch.cinch"),
        common::cinch_corpus::source("salsa_compiler", "n_2"),
    )
    .expect("write cinch/epoch.cinch");

    copy_tree(&compiler_dir.join("cinch"), &dir.join("cinch"));

    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main.cinch");
    dir
}

/// Copy a compiler module tree into the fixture, so every module the copied
/// sources import (including modules added since this test was written) is
/// present under its path-derived name.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap_or_else(|e| panic!("create {}: {e}", to.display()));
    for entry in std::fs::read_dir(from).unwrap_or_else(|e| panic!("read {}: {e}", from.display())) {
        let entry = entry.expect("directory entry");
        let source = entry.path();
        let destination = to.join(entry.file_name());
        if source.is_dir() {
            copy_tree(&source, &destination);
        } else {
            std::fs::copy(&source, &destination)
                .unwrap_or_else(|e| panic!("copy {}: {e}", source.display()));
        }
    }
}

fn build_and_run(tag: &str, main_src: &str, threads: usize) -> Output {
    let dir = project(tag, main_src);
    let exe = dir.join("prog_dbg");
    let profile = TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..TargetProfile::native()
    };
    drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap_or_else(|e| panic!("build failed: {e}"));

    let mut cmd = Command::new(&exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_THREADS", threads.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn program");
    let start = Instant::now();
    loop {
        if child.try_wait().expect("poll").is_some() {
            let out = child.wait_with_output().expect("output");
            let _ = std::fs::remove_dir_all(&dir);
            return out;
        }
        if start.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&dir);
            panic!("timed out after 60s");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn salsa_compiler_cross_module_early_cutoff_transparent_soundness_and_lowering_scope() {
    let src = common::cinch_corpus::source("salsa_compiler", "salsa_compiler_cross_module_early_cutoff_transparent_soundness_and_lowering_scope");
    let out = build_and_run("salsa_e2e", src, 4);
    assert_eq!(
        out.status.code(),
        Some(0),
        "salsa_compiler failed (code {:?}):\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn salsa_compiler_persists_query_db_across_separate_os_processes() {
    let dir = project(
        "salsa_persist",
        common::cinch_corpus::source("salsa_compiler", "salsa_compiler_persists_query_db_across_separate_os_processes"),
    );
    let exe = dir.join("prog_persist");
    let profile = TargetProfile {
        reclaim: true,
        rc_debug: true,
        ..TargetProfile::native()
    };
    drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap_or_else(|e| panic!("build failed: {e}"));

    let file_a = dir.join("ModA.cinch");
    let file_b = dir.join("ModB.cinch");
    let cache = dir.join("salsa.query-cache.json");

    let run_proc = |tag: &str| -> String {
        let out = Command::new(&exe)
            .current_dir(&dir)
            .env("CINCH_HEAP_LIMIT", "512M")
            .env("CINCH_LEAK_CHECK", "1")
            .env("CINCH_RC_DEBUG", "1")
            .env("CINCH_THREADS", "4")
            .output()
            .unwrap_or_else(|e| panic!("{tag}: spawn failed: {e}"));
        assert_eq!(
            out.status.code(),
            Some(0),
            "{tag} failed (code {:?}):\nstdout:\n{}\nstderr:\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };

    // Process 1: cold build populates on-disk query cache (schema 2, no raw source text)
    std::fs::write(
        &file_a,
        common::cinch_corpus::source("salsa_compiler", "salsa_compiler_persists_query_db_across_separate_os_processes_2"),
    )
    .unwrap();
    std::fs::write(
        &file_b,
        common::cinch_corpus::source("salsa_compiler", "salsa_compiler_persists_query_db_across_separate_os_processes_5"),
    )
    .unwrap();
    assert_eq!(run_proc("process1_cold"), "checks=1,emits=1");
    assert!(cache.exists(), "query cache file must be written to disk");
    let cache_text = std::fs::read_to_string(&cache).unwrap();
    assert!(
        cache_text.contains("\"schema\":2"),
        "expected compact schema v2 query cache, got:\n{cache_text}"
    );
    assert!(
        !cache_text.contains("helper x = x + 1"),
        "source file text must NOT be duplicated in query cache JSON:\n{cache_text}"
    );
    // Verify atomic rename left zero stray .tmp staging files
    let stray_tmps: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
        .collect();
    assert!(
        stray_tmps.is_empty(),
        "atomic save must not leave temp staging files behind: {stray_tmps:?}"
    );

    // Process 1b (fresh OS process, ZERO edits): must hit 100% cache AND skip rewriting cache file!
    let mtime_before = std::fs::metadata(&cache).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    assert_eq!(run_proc("process1b_clean_noop"), "checks=0,emits=0");
    let mtime_after = std::fs::metadata(&cache).unwrap().modified().unwrap();
    assert_eq!(
        mtime_before, mtime_after,
        "clean no-op build must NOT rewrite the on-disk query cache file"
    );

    // Process 2 (fresh OS process): opaque body edit in ModA -> ModB stays 100% GREEN!
    std::fs::write(
        &file_a,
        common::cinch_corpus::source("salsa_compiler", "salsa_compiler_persists_query_db_across_separate_os_processes_3"),
    )
    .unwrap();
    assert_eq!(run_proc("process2_opaque_body_cutoff"), "checks=0,emits=0");

    // Process 3 (fresh OS process): VisTransparent `spec` edit in ModA -> ModB MUST re-check & re-emit!
    std::fs::write(
        &file_a,
        common::cinch_corpus::source("salsa_compiler", "salsa_compiler_persists_query_db_across_separate_os_processes_4"),
    )
    .unwrap();
    assert_eq!(run_proc("process3_transparent_invalidation"), "checks=1,emits=1");

    // Process 4 (fresh OS process): corrupt cache file -> graceful advisory fallback, zero crash!
    std::fs::write(&cache, "{not valid json").unwrap();
    assert_eq!(run_proc("process4_corrupt_fallback"), "checks=1,emits=1");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn salsa_compiler_parallel_deps_singleflight_and_restored_body_hash() {
    let src = common::cinch_corpus::source("salsa_compiler", "salsa_compiler_parallel_deps_singleflight_and_restored_body_hash");
    let out = build_and_run("salsa_par_sf", src, 4);
    assert_eq!(
        out.status.code(),
        Some(0),
        "salsa_par_sf failed (code {:?}):\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn scratch_dir(tag: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_salsa_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("scratch directory");
    dir
}

#[test]
fn cinch_build_default_query_cache_end_to_end() {
    let dir = scratch_dir("default_cinch_build");
    let main_file = dir.join("Main.cinch");
    let exe_file = dir.join("app");
    let ir_file = dir.join("app.ll");
    let cache_file = dir.join("app.ll.query-cache.json");

    let base_src = common::cinch_corpus::source("salsa_compiler", "cinch_build_default_query_cache_end_to_end");
    fs::write(&main_file, base_src).unwrap();

    let opts = cinch::driver::DriverOptions::default();

    // 1. Cold build: creates exe, .ll, and schema-v2 .ll.query-cache.json
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::Build,
        &main_file,
        Some(&exe_file),
        &opts,
    )
    .expect("cold cinch build");
    assert_eq!(code, 0);
    assert!(exe_file.is_file());
    assert!(ir_file.is_file());
    assert!(cache_file.is_file());
    let cache_text = fs::read_to_string(&cache_file).unwrap();
    assert!(
        cache_text.contains("\"schema\":2"),
        "expected schema 2 in query cache: {cache_text}"
    );
    assert!(
        cache_text.len() < 1024 && !cache_text.contains("\"ir\":") && !cache_text.contains("define "),
        "query cache must be a tiny metadata sidecar with zero IR duplication, got {} bytes: {cache_text}",
        cache_text.len()
    );
    let stray: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
        .collect();
    assert!(stray.is_empty(), "stray tmp files left behind: {stray:?}");

    let run_exit = |p: &std::path::Path| -> i32 {
        std::process::Command::new(p)
            .status()
            .expect("run built binary")
            .code()
            .unwrap_or(-1)
    };
    assert_eq!(run_exit(&exe_file), 42);

    // 2. Clean no-op rebuild: skips compile AND link (mtimes preserved)
    let exe_mtime_1 = fs::metadata(&exe_file).unwrap().modified().unwrap();
    let ir_mtime_1 = fs::metadata(&ir_file).unwrap().modified().unwrap();
    let cache_mtime_1 = fs::metadata(&cache_file).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::Build,
        &main_file,
        Some(&exe_file),
        &opts,
    )
    .expect("clean no-op cinch build");
    assert_eq!(code, 0);
    assert_eq!(fs::metadata(&exe_file).unwrap().modified().unwrap(), exe_mtime_1);
    assert_eq!(fs::metadata(&ir_file).unwrap().modified().unwrap(), ir_mtime_1);
    assert_eq!(fs::metadata(&cache_file).unwrap().modified().unwrap(), cache_mtime_1);

    // 3. Comment + blank-line edit: span-free token stream unchanged -> cache hit!
    let commented_src = common::cinch_corpus::source("salsa_compiler", "cinch_build_default_query_cache_end_to_end_2");
    fs::write(&main_file, commented_src).unwrap();
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::Build,
        &main_file,
        Some(&exe_file),
        &opts,
    )
    .expect("comment-only cinch build");
    assert_eq!(code, 0);
    assert_eq!(
        fs::metadata(&exe_file).unwrap().modified().unwrap(),
        exe_mtime_1,
        "comment/whitespace edit should hit span-free query cache without relinking"
    );
    assert_eq!(run_exit(&exe_file), 42);

    // 4. Delete binary while keeping cache -> IrHit re-links from verified IR on disk
    fs::remove_file(&exe_file).unwrap();
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::Build,
        &main_file,
        Some(&exe_file),
        &opts,
    )
    .expect("relink from cached IR");
    assert_eq!(code, 0);
    assert_eq!(run_exit(&exe_file), 42);

    // 5. Semantic edit -> cache miss, rebuilds binary with new behavior
    fs::write(&main_file, common::cinch_corpus::source("salsa_compiler", "cinch_build_default_query_cache_end_to_end_3")).unwrap();
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::Build,
        &main_file,
        Some(&exe_file),
        &opts,
    )
    .expect("semantic edit cinch build");
    assert_eq!(code, 0);
    assert_eq!(run_exit(&exe_file), 77);

    // 6. Type error fails cleanly and does NOT corrupt the persisted cache
    let cache_before_err = fs::read_to_string(&cache_file).unwrap();
    fs::write(&main_file, common::cinch_corpus::source("salsa_compiler", "cinch_build_default_query_cache_end_to_end_4")).unwrap();
    assert!(
        cinch::driver::driver_opts(
            cinch::driver::Mode::Build,
            &main_file,
            Some(&exe_file),
            &opts,
        )
        .is_err(),
        "ill-typed edit must fail"
    );
    assert_eq!(
        fs::read_to_string(&cache_file).unwrap(),
        cache_before_err,
        "failed build must not overwrite persisted query cache"
    );

    // 7. Flag change (--opt-level 2) invalidates epoch cleanly
    fs::write(&main_file, common::cinch_corpus::source("salsa_compiler", "cinch_build_default_query_cache_end_to_end_5")).unwrap();
    let mut opt_opts = cinch::driver::DriverOptions::default();
    opt_opts.opt_level = Some(2);
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::Build,
        &main_file,
        Some(&exe_file),
        &opt_opts,
    )
    .expect("opt-level 2 cinch build");
    assert_eq!(code, 0);
    assert_eq!(run_exit(&exe_file), 77);
    assert_ne!(
        fs::read_to_string(&cache_file).unwrap(),
        cache_before_err,
        "flag change must produce a new epoch in the persisted cache"
    );

    // 8. Mode::EmitIr uses the same tiny metadata-only cache (no double serialization)
    let emit_ir = dir.join("standalone.ll");
    let emit_cache = dir.join("standalone.ll.query-cache.json");
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::EmitIr,
        &main_file,
        Some(&emit_ir),
        &opts,
    )
    .expect("cold emit-ir");
    assert_eq!(code, 0);
    assert!(emit_ir.is_file());
    let emit_cache_text = fs::read_to_string(&emit_cache).unwrap();
    assert!(
        emit_cache_text.len() < 1024 && !emit_cache_text.contains("\"ir\":"),
        "emit-ir query cache must be metadata-only: {emit_cache_text}"
    );
    let emit_ir_mtime = fs::metadata(&emit_ir).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(&main_file, common::cinch_corpus::source("salsa_compiler", "cinch_build_default_query_cache_end_to_end_6")).unwrap();
    let code = cinch::driver::driver_opts(
        cinch::driver::Mode::EmitIr,
        &main_file,
        Some(&emit_ir),
        &opts,
    )
    .expect("warm emit-ir comment edit");
    assert_eq!(code, 0);
    assert_eq!(
        fs::metadata(&emit_ir).unwrap().modified().unwrap(),
        emit_ir_mtime,
        "comment-only emit-ir must hit cache without rewriting .ll"
    );
}

#[test]
fn salsa_persist_error_isolation_and_epoch_invalidation() {
    let dir = scratch_dir("persist_err_epoch");
    let entry_path = dir.join("Entry.cinch");
    let cache_path = dir.join("Entry.ll.query-cache.json");
    fs::write(
        &entry_path,
        common::cinch_corpus::source("salsa_compiler", "salsa_persist_error_isolation_and_epoch_invalidation_2"),
    )
    .unwrap();

    let src = common::cinch_corpus::fill(&common::cinch_corpus::source("salsa_compiler", "salsa_persist_error_isolation_and_epoch_invalidation"), &[("entry", &(entry_path.display()).to_string()), ("cache", &(cache_path.display()).to_string())]);
    let out = build_and_run("salsa_persist_err_epoch", &src, 2);
    assert_eq!(
        out.status.code(),
        Some(0),
        "salsa_persist_err_epoch failed (code {:?}):\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}


