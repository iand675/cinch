//! Stage 3 integration tests for:
//! - #294 & #161: Fail-fast missing-input checks, demand-driven indexed `.cpk`
//!   loading, and deterministic rejection of corrupted `.cpk` headers and
//!   tampered imported module contracts.
//! - #306: Zero-config Stage 3 `cinch check`, `cinch build`, `cinch run`,
//!   `cinch emit-ir`, `cinch emit-object`, and `cinch base-artifact [--out]`
//!   including automatic rebuild when a cached base artifact is damaged.
//! - #161 ([CT-093]): Summary-guided demand-driven portable body importing
//!   (`object-lss-summaries`: closed function factories & higher-order
//!   callbacks imported and specialized; uncalled callback slots skipped).

mod common;

use cinch::json_util::{parse_json, Json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

fn sha256_file(path: &Path) -> String {
    format!("{:x}", Sha256::digest(std::fs::read(path).expect("read file for sha256")))
}

/// Resolve the real self-hosted Stage 3 compiler binary (not the
/// `cinch-stage-targets` `frontend` shell wrapper stored in
/// `CINCH_TEST_COMPILER`).
fn raw_stage3_compiler() -> PathBuf {
    if let Some(standalone) = std::env::var_os("CINCH_TEST_STANDALONE") {
        let candidate = PathBuf::from(standalone).join("cinch");
        if candidate.is_file() {
            return candidate.canonicalize().unwrap_or(candidate);
        }
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir.parent().unwrap_or(manifest_dir);
    for candidate in [
        repo_root.join("build/bootstrap/stage3/cinch"),
        repo_root.join("build/modules/cinch"),
    ] {
        if candidate.is_file() {
            return candidate.canonicalize().unwrap_or(candidate);
        }
    }
    common::stage3_cli::stage3_compiler()
}

fn zero_cfg_cmd(exe: &Path, cwd: &Path, cache: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.current_dir(cwd)
        .env("CINCH_SHARED_CACHE", cache)
        .env_remove("CINCH_BASE_ARTIFACT")
        .env_remove("CINCH_BASE_ARTIFACT_DIR")
        .env_remove("CINCH_BASE_INTERFACES")
        .env_remove("CINCH_INTERFACES")
        .env_remove("CINCH_OBJECTS")
        .env_remove("CINCH_TEST_INTERFACES")
        .env_remove("CINCH_TEST_OBJECTS")
        .env_remove("_");
    cmd
}

fn minimal_main_src() -> &'static str {
    common::cinch_corpus::source("fast_cpk_and_zero_config", "minimal_main")
}

fn multi_stdlib_src() -> &'static str {
    common::cinch_corpus::source("fast_cpk_and_zero_config", "multi_stdlib")
}

fn broken_type_src() -> &'static str {
    common::cinch_corpus::source("fast_cpk_and_zero_config", "broken_type")
}

fn multi_file_helper_src() -> &'static str {
    common::cinch_corpus::source("fast_cpk_and_zero_config", "multi_file_helper")
}

fn multi_file_app_src() -> &'static str {
    common::cinch_corpus::source("fast_cpk_and_zero_config", "multi_file_app")
}

fn ct093_producer_src() -> &'static str {
    common::cinch_corpus::source("fast_cpk_and_zero_config", "ct093_producer")
}

fn ct093_client_factory_src() -> &'static str {
    common::cinch_corpus::source("fast_cpk_and_zero_config", "ct093_client_factory")
}

fn ct093_client_uncalled_src() -> &'static str {
    common::cinch_corpus::source("fast_cpk_and_zero_config", "ct093_client_uncalled")
}

#[test]
fn source_frontend_exercises_demand_driven_stdlib_closure() {
    common::source_frontend::check_sources(minimal_main_src(), "Main.cinch")
        .expect("check minimal_main via selected source_frontend");
    assert_eq!(
        common::source_frontend::run_source(multi_stdlib_src()),
        Ok(0),
        "run multi_stdlib via selected source_frontend"
    );
}

#[test]
fn zero_config_stage3_cli_check_build_run_emit_and_base_artifact() {
    let stage3 = raw_stage3_compiler();
    let work = tempfile::tempdir().expect("tempdir");
    let cache = tempfile::tempdir().expect("cache tempdir");

    // 1. `cinch base-artifact` and `cinch base-artifact --out <dir>`
    let ba_out = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .arg("base-artifact")
        .output()
        .expect("run cinch base-artifact");
    assert_eq!(
        ba_out.status.code(),
        Some(0),
        "base-artifact failed: {}",
        String::from_utf8_lossy(&ba_out.stderr)
    );
    let cached_ba_dir = PathBuf::from(String::from_utf8_lossy(&ba_out.stdout).trim());
    assert!(cached_ba_dir.join("base.o").is_file(), "missing base.o in {cached_ba_dir:?}");
    assert!(
        cached_ba_dir.join("build/package.cpk").is_file(),
        "missing build/package.cpk in {cached_ba_dir:?}"
    );
    assert!(
        cached_ba_dir.join("libcinchruntime.a").is_file(),
        "missing libcinchruntime.a in {cached_ba_dir:?}"
    );
    assert!(
        cached_ba_dir.join("base-objects.json").is_file(),
        "missing base-objects.json in {cached_ba_dir:?}"
    );

    let explicit_out = work.path().join("explicit-ba");
    let ba_explicit = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .args(["base-artifact", "--out"])
        .arg(&explicit_out)
        .output()
        .expect("run cinch base-artifact --out");
    assert_eq!(
        ba_explicit.status.code(),
        Some(0),
        "base-artifact --out failed: {}",
        String::from_utf8_lossy(&ba_explicit.stderr)
    );
    assert!(explicit_out.join("build/package.cpk").is_file());

    // 2. Zero-config `check`, `check --format sarif`, `build -o`, `run`, `emit-ir`, `emit-object`
    let main_file = work.path().join("Main.cinch");
    let multi_file = work.path().join("Multi.cinch");
    let broken_file = work.path().join("Broken.cinch");
    std::fs::write(&main_file, minimal_main_src()).unwrap();
    std::fs::write(&multi_file, multi_stdlib_src()).unwrap();
    std::fs::write(&broken_file, broken_type_src()).unwrap();

    let chk = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .env("CINCH_LEAK_CHECK", "1")
        .arg("check")
        .arg(&main_file)
        .output()
        .unwrap();
    assert_eq!(chk.status.code(), Some(0), "{}", String::from_utf8_lossy(&chk.stderr));
    assert!(
        String::from_utf8_lossy(&chk.stderr).contains("leaked=0"),
        "expected leaked=0 in stderr: {}",
        String::from_utf8_lossy(&chk.stderr)
    );

    let chk_broken = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .args(["check", "--format", "sarif"])
        .arg(&broken_file)
        .output()
        .unwrap();
    assert_ne!(chk_broken.status.code(), Some(0));
    let sarif = parse_json(&String::from_utf8_lossy(&chk_broken.stdout)).expect("valid SARIF JSON");
    assert_eq!(sarif.get("version").and_then(Json::as_str), Some("2.1.0"));

    let built_bin = work.path().join("multi_bin");
    let bld = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .arg("build")
        .arg(&multi_file)
        .arg("-o")
        .arg(&built_bin)
        .output()
        .unwrap();
    assert_eq!(bld.status.code(), Some(0), "{}", String::from_utf8_lossy(&bld.stderr));
    let exec_out = Command::new(&built_bin)
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .unwrap();
    assert_eq!(exec_out.status.code(), Some(0), "{}", String::from_utf8_lossy(&exec_out.stderr));
    assert!(String::from_utf8_lossy(&exec_out.stderr).contains("leaked=0"));

    let ir_file = work.path().join("main.ll");
    let eir = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .arg("emit-ir")
        .arg(&main_file)
        .arg("-o")
        .arg(&ir_file)
        .output()
        .unwrap();
    assert_eq!(eir.status.code(), Some(0), "{}", String::from_utf8_lossy(&eir.stderr));
    assert!(std::fs::read_to_string(&ir_file).unwrap().contains("define "));

    let obj_file = work.path().join("main.o");
    let eobj = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .arg("emit-object")
        .arg(&main_file)
        .arg("-o")
        .arg(&obj_file)
        .output()
        .unwrap();
    assert_eq!(eobj.status.code(), Some(0), "{}", String::from_utf8_lossy(&eobj.stderr));
    assert!(obj_file.is_file());

    // 3. Multi-file local sibling project zero-config `check` & `run`
    let proj_dir = work.path().join("proj");
    std::fs::create_dir_all(proj_dir.join("helper")).unwrap();
    std::fs::write(proj_dir.join("helper/double.cinch"), multi_file_helper_src()).unwrap();
    std::fs::write(proj_dir.join("App.cinch"), multi_file_app_src()).unwrap();

    let proj_run = zero_cfg_cmd(&stage3, &proj_dir, cache.path())
        .args(["run", "App.cinch"])
        .output()
        .unwrap();
    assert_eq!(
        proj_run.status.code(),
        Some(0),
        "multi-file run failed: {}",
        String::from_utf8_lossy(&proj_run.stderr)
    );

    // 4. Isolated compiler binary outside workspace detects damaged cached `.cpk` and auto-rebuilds.
    // Use `/tmp` explicitly because `cinch-stage-targets` sets `TMPDIR` inside `<repo>/build/...`,
    // whose ancestor directory would otherwise find `<repo>/build/modules/serve-base-objects.json`.
    let iso_root = tempfile::Builder::new()
        .prefix("cinch-zero-cfg-iso-")
        .tempdir_in("/tmp")
        .expect("isolated /tmp dir");
    let iso_bin_dir = iso_root.path().join("iso_bin");
    let iso_cwd = iso_root.path().join("iso_cwd");
    std::fs::create_dir_all(&iso_bin_dir).unwrap();
    std::fs::create_dir_all(&iso_cwd).unwrap();
    let iso_cinch = iso_bin_dir.join("cinch");
    std::fs::copy(&stage3, &iso_cinch).unwrap();

    // Ensure the isolated cache is populated first from outside the repo.
    let seed_ba = zero_cfg_cmd(&iso_cinch, &iso_cwd, cache.path())
        .env("PATH", "/usr/bin:/bin")
        .arg("base-artifact")
        .output()
        .unwrap();
    assert_eq!(seed_ba.status.code(), Some(0));
    let iso_ba_dir = PathBuf::from(String::from_utf8_lossy(&seed_ba.stdout).trim());

    std::fs::write(iso_ba_dir.join("build/package.cpk"), b"CORRUPTED_PACKAGE_HEADER").unwrap();
    let rebuilt_exe = iso_cwd.join("rebuilt_main");
    let rebuilt = zero_cfg_cmd(&iso_cinch, &iso_cwd, cache.path())
        .env("PATH", "/usr/bin:/bin")
        .env("CINCH_DEBUG_BASE_ARTIFACT", "1")
        .arg("build")
        .arg(&main_file)
        .arg("-o")
        .arg(&rebuilt_exe)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&rebuilt.stderr);
    assert_eq!(rebuilt.status.code(), Some(0), "damaged cache rebuild failed: {stderr}");
    assert!(
        stderr.contains("does not verify") && stderr.contains("stored "),
        "expected verify-failure rebuild log, got: {stderr}"
    );
    assert_eq!(Command::new(&rebuilt_exe).status().unwrap().code(), Some(0));
}

#[test]
fn lazy_cpk_fail_fast_and_corrupted_package_soundness() {
    let stage3 = raw_stage3_compiler();
    let work = tempfile::tempdir().expect("tempdir");
    let cache = tempfile::tempdir().expect("cache tempdir");

    // Materialize a real base artifact `.cpk` for testing
    let ba_out = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .arg("base-artifact")
        .output()
        .unwrap();
    assert_eq!(ba_out.status.code(), Some(0));
    let ba_dir = PathBuf::from(String::from_utf8_lossy(&ba_out.stdout).trim());
    let base_cpk = ba_dir.join("build/package.cpk");

    // 1. Fail-fast missing input file (with and without `--interfaces`)
    let missing = work.path().join("DoesNotExist.cinch");
    for with_flag in [false, true] {
        let mut cmd = zero_cfg_cmd(&stage3, work.path(), cache.path());
        if with_flag {
            cmd.arg("--interfaces").arg(&base_cpk);
        }
        let out = cmd.arg("check").arg(&missing).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("cannot read source"),
            "unexpected stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 2. Corrupted `.cpk` header deterministically rejected
    let main_file = work.path().join("Main.cinch");
    std::fs::write(&main_file, minimal_main_src()).unwrap();
    let bad_cpk = work.path().join("bad_header.cpk");
    std::fs::write(&bad_cpk, b"BADMAGIC_NOT_CINCHPK1_0123456789").unwrap();
    let bad_out = Command::new(&stage3)
        .current_dir(work.path())
        .arg("--interfaces")
        .arg(&bad_cpk)
        .arg("check")
        .arg(&main_file)
        .output()
        .unwrap();
    assert_ne!(bad_out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&bad_out.stderr).contains("invalid interface package header"),
        "expected header rejection: {}",
        String::from_utf8_lossy(&bad_out.stderr)
    );

    // 3. Tampered imported module contract inside valid `.cpk` container rejected
    let mut cpk_bytes = std::fs::read(&base_cpk).unwrap();
    let needle = b"draft-0.2+amendments";
    let pos = cpk_bytes
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("find language tag in base.cpk");
    cpk_bytes[pos] = b'X';
    let tampered_cpk = work.path().join("tampered_contract.cpk");
    std::fs::write(&tampered_cpk, &cpk_bytes).unwrap();
    let diag_base = work.path().join("tampered_diag");
    let tampered_out = Command::new(&stage3)
        .current_dir(work.path())
        .args(["--check-types", "--interfaces"])
        .arg(&tampered_cpk)
        .arg(&main_file)
        .arg(&diag_base)
        .output()
        .unwrap();
    assert_ne!(tampered_out.status.code(), Some(0));
    let diag_text = std::fs::read_to_string(work.path().join("tampered_diag.diagnostics"))
        .unwrap_or_default();
    assert!(
        diag_text.contains("malformed interface contract envelope"),
        "expected contract envelope rejection, got: {diag_text}"
    );

    // 4. Demand-driven `--time-check-types` decodes + validates in well under 250 ms
    let timing_base = work.path().join("timing_diag");
    let timing_out = Command::new(&stage3)
        .current_dir(work.path())
        .args(["--time-check-types", "--interfaces"])
        .arg(&base_cpk)
        .arg(&main_file)
        .arg(&timing_base)
        .output()
        .unwrap();
    assert_eq!(timing_out.status.code(), Some(0));
    let report = parse_json(&String::from_utf8_lossy(&timing_out.stdout)).expect("timing JSON");
    let decode_ns = report.get("decode_ns").and_then(Json::as_num).expect("decode_ns");
    let validate_ns = report.get("validate_ns").and_then(Json::as_num).expect("validate_ns");
    assert!(
        decode_ns + validate_ns < 250_000_000.0,
        "expected demand-driven decode+validate < 250ms, got decode_ns={decode_ns} validate_ns={validate_ns}"
    );
}

#[test]
fn ct093_summary_guided_demand_driven_factory_and_uncalled_callback() {
    let stage3 = raw_stage3_compiler();
    let work = tempfile::tempdir().expect("tempdir");
    let cache = tempfile::tempdir().expect("cache tempdir");

    // Resolve base artifact for `--emit-object`
    let ba_out = zero_cfg_cmd(&stage3, work.path(), cache.path())
        .arg("base-artifact")
        .output()
        .unwrap();
    assert_eq!(ba_out.status.code(), Some(0));
    let ba_dir = PathBuf::from(String::from_utf8_lossy(&ba_out.stdout).trim());
    let base_cpk = ba_dir.join("build/package.cpk");
    let base_cfg = ba_dir.join("base-objects.json");
    let base_obj = ba_dir.join("base.o");
    let runtime_ar = ba_dir.join("libcinchruntime.a");

    // 1. Compile producer (`demo/factory.cinch`) to `provider.o` + `provider.cpk` and remove producer source
    std::fs::create_dir_all(work.path().join("demo")).unwrap();
    let producer_file = work.path().join("demo/factory.cinch");
    std::fs::write(&producer_file, ct093_producer_src()).unwrap();
    let emit_obj = Command::new(&stage3)
        .current_dir(work.path())
        .args(["--emit-object", "--interfaces"])
        .arg(&base_cpk)
        .arg("--objects")
        .arg(&base_cfg)
        .args(["demo/factory.cinch", "provider.ll", "provider.o", "provider.cpk"])
        .output()
        .unwrap();
    assert_eq!(
        emit_obj.status.code(),
        Some(0),
        "producer --emit-object failed: {} {}",
        String::from_utf8_lossy(&emit_obj.stderr),
        std::fs::read_to_string(work.path().join("provider.ll.diagnostics")).unwrap_or_default()
    );
    std::fs::remove_file(&producer_file).unwrap();

    // Verify `provider.cpk` recorded per-unit `"lss"` summaries in `units` for `demo/factory`
    let meta_json: serde_json::Value =
        serde_json::from_str(&common::object_metadata(&work.path().join("provider"))).unwrap();
    let units = meta_json
        .get("units")
        .expect("provider.cpk must record units");
    let units_text = units.to_string();
    assert!(
        units_text.contains("\"lss\"")
            && units_text.contains("make-adder")
            && units_text.contains("ignore-callback"),
        "expected per-unit lss summaries for make-adder and ignore-callback in units: {units_text}"
    );

    let provider_o = work.path().join("provider.o");
    let provider_cpk = work.path().join("provider.cpk");
    let objects_json = work.path().join("objects.json");
    let triple = cinch::core::TargetProfile::native().triple;
    std::fs::write(
        &objects_json,
        Json::obj(vec![
            ("schema", Json::Num(1.0)),
            ("target", Json::Str(triple.clone())),
            ("object", Json::Str(provider_o.display().to_string())),
            ("metadata", Json::Str(provider_cpk.display().to_string())),
            ("object_sha256", Json::Str(sha256_file(&provider_o))),
            ("metadata_sha256", Json::Str(sha256_file(&provider_cpk))),
        ])
        .to_text(),
    )
    .unwrap();

    // 2. Client 1: `make-adder` (closed factory) + `apply-twice` (higher-order callback)
    let client1 = work.path().join("ClientFactory.cinch");
    let client1_ir = work.path().join("client_factory.ll");
    std::fs::write(&client1, ct093_client_factory_src()).unwrap();
    let c1_out = Command::new(&stage3)
        .current_dir(work.path())
        .args(["--release", "--emit-ir", "--interfaces"])
        .arg(&provider_cpk)
        .arg("--objects")
        .arg(&objects_json)
        .arg(&client1)
        .arg(&client1_ir)
        .output()
        .unwrap();
    assert_eq!(
        c1_out.status.code(),
        Some(0),
        "client1 --emit-ir failed: {}",
        std::fs::read_to_string(work.path().join("client_factory.ll.diagnostics"))
            .unwrap_or_default()
    );
    let ir1 = std::fs::read_to_string(&client1_ir).unwrap();
    assert!(
        ir1.contains("cinch.typed.i.demo$2ffactory$2emake$2dadder")
            && ir1.contains("cinch.typed.i.demo$2ffactory$2eapply$2dtwice"),
        "expected CT-093 demand-driven specialization of closed factory `make-adder` and callback consumer `apply-twice` in client IR:\n{ir1}"
    );
    let main_fn_section = ir1
        .split("define i64 @\"cinch.typed.main\"()")
        .nth(1)
        .and_then(|s| s.split("\n}").next())
        .expect("locate cinch.typed.main body");
    assert!(
        !main_fn_section.contains("@__apply"),
        "expected zero dynamic @__apply calls in devirtualized cinch.typed.main:\n{main_fn_section}"
    );

    let exe1 = work.path().join("client_factory_exe");
    let clang = std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into());
    let mut link1 = Command::new(&clang);
    link1
        .args(["-O2", "-Wno-override-module"])
        .arg(&client1_ir)
        .arg(&provider_o)
        .arg(&base_obj)
        .arg(&runtime_ar)
        .arg("-o")
        .arg(&exe1);
    if cfg!(target_os = "linux") {
        link1.args(["-ldl", "-lpthread", "-lm"]);
    }
    assert!(link1.status().unwrap().success());
    let run1 = Command::new(&exe1).env("CINCH_LEAK_CHECK", "1").output().unwrap();
    assert_eq!(run1.status.code(), Some(0), "{}", String::from_utf8_lossy(&run1.stderr));
    assert!(String::from_utf8_lossy(&run1.stderr).contains("leaked=0"));

    // 3. Client 2: adversarial `ignore-callback` (`called_params == [false, false]`, `ret_closed == false`)
    // MUST NOT import/duplicate `ignore-callback.sp` into the client module!
    let client2 = work.path().join("ClientUncalled.cinch");
    let client2_ir = work.path().join("client_uncalled.ll");
    std::fs::write(&client2, ct093_client_uncalled_src()).unwrap();
    let c2_out = Command::new(&stage3)
        .current_dir(work.path())
        .args(["--release", "--emit-ir", "--interfaces"])
        .arg(&provider_cpk)
        .arg("--objects")
        .arg(&objects_json)
        .arg(&client2)
        .arg(&client2_ir)
        .output()
        .unwrap();
    assert_eq!(
        c2_out.status.code(),
        Some(0),
        "client2 --emit-ir failed: {}",
        std::fs::read_to_string(work.path().join("client_uncalled.ll.diagnostics"))
            .unwrap_or_default()
    );
    let ir2 = std::fs::read_to_string(&client2_ir).unwrap();
    assert!(
        !ir2.contains("cinch.typed.i.demo$2ffactory$2eignore$2dcallback"),
        "adversarial uncalled-callback function `ignore-callback` must NOT be demand-imported into client IR:\n{ir2}"
    );

    let exe2 = work.path().join("client_uncalled_exe");
    let mut link2 = Command::new(&clang);
    link2
        .args(["-O2", "-Wno-override-module"])
        .arg(&client2_ir)
        .arg(&provider_o)
        .arg(&base_obj)
        .arg(&runtime_ar)
        .arg("-o")
        .arg(&exe2);
    if cfg!(target_os = "linux") {
        link2.args(["-ldl", "-lpthread", "-lm"]);
    }
    assert!(link2.status().unwrap().success());
    let run2 = Command::new(&exe2).env("CINCH_LEAK_CHECK", "1").output().unwrap();
    assert_eq!(run2.status.code(), Some(0), "{}", String::from_utf8_lossy(&run2.stderr));
    assert!(String::from_utf8_lossy(&run2.stderr).contains("leaked=0"));
}
