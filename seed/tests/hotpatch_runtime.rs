//! End-to-end live hotpatching & migration integration tests.
//!
//! Exercises the working-tree `cinch hotpatch` CLI (`inspect`, `verify`,
//! `bundle`, `rollback`) together with `Effect.Evolution` and the runtime's
//! `dlopen`/`dlsym` live bundle loader, linear state migration callback,
//! frame-guarded dispatch, and authorized rollback.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn cinch_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cinch"))
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("seed has repo root parent")
        .to_path_buf()
}

fn make_temp_dir(label: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!(
        "cinch_hotpatch_test_{}_{}_{}",
        label,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

fn run_cinch(args: &[&str], cwd: &Path) -> std::process::Output {
    let mut cmd = Command::new(cinch_bin());
    cmd.args(args).current_dir(cwd);
    if std::env::var_os("CINCH_CLANG").is_none() && Path::new("/usr/bin/clang-20").exists() {
        cmd.env("CINCH_CLANG", "clang-20");
    }
    cmd.output().expect("spawn cinch")
}

#[test]
fn cli_hotpatch_inspect_verify_bundle_and_live_swap_with_migration_and_rollback() {
    let dir = make_temp_dir("live_swap");

    // Revision 1: StateV1 encoded as an I64 counter payload; step adds delta.
    let v1_src = r#"
#[hotpatch(strategy = "drain", version = 1)]
module Counter where
  import Prim.Machine

  #[hotpatch(state = 1)]
  record StateV1 where
    value :: I64

  #[hotpatch(slot = "counter_step")]
  step :: I64 -> I64 -> I64
  step x delta = wrapping-add-i64 x delta

  foreign export ccall "counter_step" step :: I64 -> I64 -> I64
"#;

    // Revision 2: StateV2 splits value into base + bonus (packed as base*1000 + bonus),
    // proves checked linear migration + authorized rollback, and exports C entry points
    // for the live runtime evolution engine.
    let v2_src = r#"
#[hotpatch(strategy = "drain", version = 2)]
module Counter where
  import Prim.Machine

  #[hotpatch(state = 1)]
  record StateV1 where
    value :: I64

  #[hotpatch(state = 2)]
  record StateV2 where
    base :: I64
    bonus :: I64

  migrate-state :: StateV1 %1 -> StateV2
  migrate-state s = StateV2 { base = s.value, bonus = 5 }

  rollback-state :: StateV2 %1 -> StateV1
  rollback-state s = StateV1 { value = wrapping-add-i64 s.base s.bonus }

  upgrade StateV1 to StateV2 where
    migrate = migrate-state
    rollback = rollback-state
    strategy = "drain"

  #[hotpatch(slot = "counter_step")]
  step :: I64 -> I64 -> I64
  step packed delta = wrapping-add-i64 packed (wrapping-mul-i64 delta 10)

  #[hotpatch(slot = "counter_migrate")]
  migrate-raw :: I64 -> I64
  migrate-raw v = wrapping-add-i64 (wrapping-mul-i64 v 1000) 5

  #[hotpatch(slot = "counter_rollback")]
  rollback-raw :: I64 -> I64
  rollback-raw packed = wrapping-add-i64 (raw-sdiv-i64 packed 1000) (raw-srem-i64 packed 1000)

  foreign export ccall "counter_step" step :: I64 -> I64 -> I64
  foreign export ccall "counter_migrate" migrate-raw :: I64 -> I64
  foreign export ccall "counter_rollback" rollback-raw :: I64 -> I64
"#;

    let v1_dir = dir.join("rev1");
    let v2_dir = dir.join("rev2");
    fs::create_dir_all(&v1_dir).unwrap();
    fs::create_dir_all(&v2_dir).unwrap();
    let v1_path = v1_dir.join("Counter.cinch");
    let v2_path = v2_dir.join("Counter.cinch");
    fs::write(&v1_path, v1_src).unwrap();
    fs::write(&v2_path, v2_src).unwrap();

    // 1. `cinch hotpatch inspect --json`
    let inspect_out = run_cinch(
        &["hotpatch", "inspect", v2_path.to_str().unwrap(), "--json"],
        &dir,
    );
    assert!(
        inspect_out.status.success(),
        "inspect failed: {}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );
    let inspect_json: serde_json::Value =
        serde_json::from_slice(&inspect_out.stdout).expect("valid inspect json");
    assert_eq!(inspect_json["module"], "Counter");
    assert_eq!(inspect_json["hotpatch_registered"], true);
    assert_eq!(inspect_json["upgrades"][0]["old"], "StateV1");
    assert_eq!(inspect_json["upgrades"][0]["new"], "StateV2");
    assert_eq!(inspect_json["upgrades"][0]["rollback"], true);
    assert_eq!(inspect_json["upgrades"][0]["strategy"], "drain");

    // 2. `cinch hotpatch verify`
    let verify_out = run_cinch(
        &[
            "hotpatch",
            "verify",
            v1_path.to_str().unwrap(),
            v2_path.to_str().unwrap(),
            "--json",
        ],
        &dir,
    );
    assert!(
        verify_out.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&verify_out.stderr)
    );

    // 3. `cinch hotpatch bundle` for V1 -> creates real .so and atomic Counter.hotpatch.json
    let out_v1_dir = dir.join("bundles_v1");
    let bundle_v1 = run_cinch(
        &[
            "hotpatch",
            "bundle",
            v1_path.to_str().unwrap(),
            "--out-dir",
            out_v1_dir.to_str().unwrap(),
            "--state-repr",
            "1",
            "--strategy",
            "drain",
        ],
        &dir,
    );
    assert!(
        bundle_v1.status.success(),
        "bundle v1 failed: {}\n{}",
        String::from_utf8_lossy(&bundle_v1.stdout),
        String::from_utf8_lossy(&bundle_v1.stderr)
    );
    let manifest_v1_path = out_v1_dir.join("Counter.hotpatch.json");
    assert!(manifest_v1_path.exists(), "manifest written for V1");

    // 4. `cinch hotpatch bundle` for V2 -> updates manifest with migrate + rollback symbols
    let out_v2_dir = dir.join("bundles_v2");
    let bundle_v2 = run_cinch(
        &[
            "hotpatch",
            "bundle",
            v2_path.to_str().unwrap(),
            "--out-dir",
            out_v2_dir.to_str().unwrap(),
            "--from",
            v1_path.to_str().unwrap(),
            "--from-repr",
            "1",
            "--state-repr",
            "2",
            "--strategy",
            "drain",
            "--migrate-symbol",
            "counter_migrate",
            "--rollback-symbol",
            "counter_rollback",
        ],
        &dir,
    );
    assert!(
        bundle_v2.status.success(),
        "bundle v2 failed: {}\n{}",
        String::from_utf8_lossy(&bundle_v2.stdout),
        String::from_utf8_lossy(&bundle_v2.stderr)
    );
    let manifest_v2_path = out_v2_dir.join("Counter.hotpatch.json");
    assert!(manifest_v2_path.exists(), "manifest written for V2");

    // Also verify `cinch hotpatch rollback` restores V1 when applied to the same out-dir
    let hist_dir = dir.join("bundles_history");
    let b1 = run_cinch(
        &[
            "hotpatch",
            "bundle",
            v1_path.to_str().unwrap(),
            "--out-dir",
            hist_dir.to_str().unwrap(),
            "--state-repr",
            "1",
        ],
        &dir,
    );
    assert!(b1.status.success(), "hist bundle v1 failed");
    let b2 = run_cinch(
        &[
            "hotpatch",
            "bundle",
            v2_path.to_str().unwrap(),
            "--out-dir",
            hist_dir.to_str().unwrap(),
            "--from-repr",
            "1",
            "--state-repr",
            "2",
            "--migrate-symbol",
            "counter_migrate",
            "--rollback-symbol",
            "counter_rollback",
        ],
        &dir,
    );
    assert!(b2.status.success(), "hist bundle v2 failed");
    let history_manifest = hist_dir.join("Counter.hotpatch.json");
    let rb_out = run_cinch(
        &[
            "hotpatch",
            "rollback",
            history_manifest.to_str().unwrap(),
        ],
        &dir,
    );
    assert!(
        rb_out.status.success(),
        "cli rollback failed: {}",
        String::from_utf8_lossy(&rb_out.stderr)
    );
    let rb_manifest: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&history_manifest).unwrap()).unwrap();
    assert_eq!(rb_manifest["state_repr"], 1);

    // 5. Build and run a Cinch host program using `Effect.Evolution` that:
    //    - loads V1 via `evo-watch-poll`
    //    - runs `counter_step(42, 10)` -> 52
    //    - polls V2 manifest -> runs `counter_migrate(52)` -> 52005
    //    - runs V2 `counter_step(52005, 10)` -> 52105
    //    - calls `evo-rollback` -> runs `counter_rollback(52105)` -> 52 + 105 = 157
    //    - runs V1 `counter_step(157, 10)` -> 167 -> returns 0 if exact match!
    let host_src = format!(
        r#"
module Main where
  import Algebra.Semigroup
  import Data.Bytes
  import Data.Nat
  import Effect.Evolution
  import Text.Show

  #[inline(never)]
  hold-bytes :: forall a. Bytes -> a -> a
  hold-bytes b x = case bytes-len b of
    _ -> x

  foreign import ccall "write" c-write :: I32 -> I64 -> I64 ->{{IO}} I64

  is-activated :: Result EvoError (Option I64) -> Bool
  is-activated r = case r of
    Ok (Some _) -> True
    other -> False

  is-ok-i64 :: Result EvoError I64 -> Bool
  is-ok-i64 r = case r of
    Ok _ -> True
    Err _ -> False

  show-res-opt :: Result EvoError (Option I64) -> String
  show-res-opt r = case r of
    Ok (Some v) -> "Ok(Some " <> int-to-string (int-from-i64 v) <> ")"
    Ok None -> "Ok(None)"
    Err e -> "Err(" <> evo-error-message e <> ")"

  show-res-i64 :: Result EvoError I64 -> String
  show-res-i64 r = case r of
    Ok v -> "Ok(" <> int-to-string (int-from-i64 v) <> ")"
    Err e -> "Err(" <> evo-error-message e <> ")"

  say :: String ->{{IO}} Unit
  say s =
    let bs = string-to-bytes (s <> "\n") in
    let _ = hold-bytes bs (c-write 1 (bytes-data bs) (int-to-i64 (nat-to-int (bytes-len bs)))) in
    ()

  main :: Unit ->{{Global, IO}} Int
  main u =
    let m = evo-module-new "counter" in
    let seed-res = evo-state-seed m 1 42 in
    let _ = ignore seed-res in
    let r1 = evo-watch-poll m "{v1}" in
    let s1 = evo-call-state m "counter_step" 10 in
    let r2 = evo-watch-poll m "{v2}" in
    let gen2 = evo-state-generation m in
    let s2 = evo-call-state m "counter_step" 10 in
    let rb = evo-rollback m in
    let s3 = evo-call-state m "counter_step" 10 in
    let err = evo-last-error m in
    let _ = say ("r1=" <> show-res-opt r1 <> " s1=" <> int-to-string (int-from-i64 s1) <> " r2=" <> show-res-opt r2 <> " gen2=" <> int-to-string (int-from-i64 gen2) <> " s2=" <> int-to-string (int-from-i64 s2) <> " rb=" <> show-res-i64 rb <> " s3=" <> int-to-string (int-from-i64 s3) <> " err=" <> err) in
    if is-activated r1 && eq-i64 s1 52 && is-activated r2 && eq-i64 gen2 3 && eq-i64 s2 52105 && is-ok-i64 rb && eq-i64 s3 167 then 0
    else 1
"#,
        v1 = manifest_v1_path.display(),
        v2 = manifest_v2_path.display(),
    );
    let host_path = dir.join("Host.cinch");
    fs::write(&host_path, host_src).unwrap();

    let run_out = run_cinch(&["run", host_path.to_str().unwrap()], &repo_root());
    assert!(
        run_out.status.success(),
        "live hotpatch host failed (status={:?}):\nstdout: {}\nstderr: {}",
        run_out.status.code(),
        String::from_utf8_lossy(&run_out.stdout),
        String::from_utf8_lossy(&run_out.stderr)
    );

    let _ = fs::remove_dir_all(&dir);
}
