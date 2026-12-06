//! End-to-end tests for pure-Cinch `Cinch.Query` (Salsa red-green query engine)
//! and `Cinch.LoweringScope`, verifying:
//!   - Content-hash input deduplication (no-op save does not bump revision)
//!   - O(1) durability shortcut (`DurHigh` queries stay fast across `DurLow` edits)
//!   - Early-cutoff backdating (recomputed query with identical hash keeps old
//!     `changed_at`, keeping downstream dependents GREEN without re-execution)
//!   - Bounded LRU payload eviction preserves permanent `MemoMeta` early cutoff
//!   - Active-stack cycle detection (`QueryCycle`) and cooperative cancellation (`QueryCanceled`)
//!   - `LoweringScope` visibility predicates (`LoweringLocal` / `LoweringModule` / `LoweringWhole`)

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;

mod common;
use common::drive_with_profile;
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
        "cinch_query_engine_{tag}_{}_{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("project directory");
    let compiler_dir = repo_root().join("compiler");
    for file in [
        "Cinch.LoweringScope.cinch",
        "Cinch.Query.Types.cinch",
        "Cinch.Query.Db.cinch",
    ] {
        std::fs::copy(compiler_dir.join(file), dir.join(file))
            .unwrap_or_else(|e| panic!("copy {file}: {e}"));
    }
    std::fs::write(dir.join("Main.cinch"), main_src).expect("write Main.cinch");
    dir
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
        if let Some(_) = child.try_wait().expect("poll") {
            let out = child.wait_with_output().expect("output");
            let _ = std::fs::remove_dir_all(&dir);
            return out;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "timeout");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn query_db_red_green_early_cutoff_durability_cycle_and_cancel() {
    let out = build_and_run(
        "red_green",
        r#"
module Main where
  import Cinch.LoweringScope
  import Cinch.Query.Types
  import Cinch.Query.Db
  import Data.Option

  main :: Unit ->{MVar, Diverge} Int
  main u =
    -- 1. LoweringScope predicates
    let scope-ok = not (lowering-scope-allows-cross-def LoweringLocal) && not (lowering-scope-allows-cross-module LoweringLocal) && lowering-scope-allows-cross-def LoweringModule && not (lowering-scope-allows-cross-module LoweringModule) && lowering-scope-allows-cross-def LoweringWhole && lowering-scope-allows-cross-module LoweringWhole in
    if not scope-ok then 1
    else
      -- 2. QueryDb setup with bounded LRU capacity 4
      let db = query-db-new 4 in
      let k-src = QSourceFile "A.cinch" in
      let k-std = QSourceFile "Prelude.cinch" in
      let k-sig = QItemSignature "A" "foo" in
      let k-use = QItemBodyCore "B" "caller" in
      let k-std-sig = QItemSignature "Prelude" "id" in

      let changed1 = query-db-set-input db k-src DurLow "h-src-1" "fn foo = 1" in
      let changed2 = query-db-set-input db k-std DurHigh "h-std-1" "id x = x" in
      -- No-op save with identical hash must NOT bump revision
      let rev-before = query-db-revision db in
      let noop = query-db-set-input db k-src DurLow "h-src-1" "fn foo = 1" in
      let rev-after = query-db-revision db in
      if not changed1 || not changed2 || noop || rev-before /= rev-after then 2
      else
        -- 3. Initial cold evaluations
        let r-std = query-db-eval db [] k-std-sig (\() -> ("sig-id", "h-sig-id", [query-key-id k-std], DurHigh)) in
        let r-sig = query-db-eval db [] k-sig (\() -> ("sig-foo", "h-sig-foo", [query-key-id k-src], DurLow)) in
        let r-use = query-db-eval db [] k-use (\() -> ("core-caller", "h-core-caller", [query-key-id k-sig], DurLow)) in
        case (r-std, r-sig, r-use) of
          (QueryRecomputed "sig-id", QueryRecomputed "sig-foo", QueryRecomputed "core-caller") ->
            -- 4. Body-only edit to A.cinch (DurLow):
            --    * k-std-sig (DurHigh) must hit O(1) QueryHitFast!
            --    * k-sig recomputes with SAME hash "h-sig-foo" -> QueryBackdated!
            --    * k-use sees k-sig.changed_at <= k-use.verified_at -> QueryHitGreen (never re-runs)!
            let edited = query-db-set-input db k-src DurLow "h-src-2" "fn foo = 2" in
            let r-std2 = query-db-eval db [] k-std-sig (\() -> ("BAD", "BAD", [], DurHigh)) in
            let r-sig2 = query-db-eval db [] k-sig (\() -> ("sig-foo", "h-sig-foo", [query-key-id k-src], DurLow)) in
            let r-use2 = query-db-eval db [] k-use (\() -> ("BAD", "BAD", [], DurLow)) in
            case (edited, r-std2, r-sig2, r-use2) of
              (True, QueryHitFast "sig-id", QueryBackdated "sig-foo", QueryHitGreen "core-caller") ->
                -- 5. Cycle detection & cooperative cancellation
                let cyc = query-db-eval db [query-key-id k-sig] k-sig (\() -> ("BAD", "BAD", [], DurLow)) in
                let _ = query-db-cancel db in
                let can = query-db-eval db [] k-use (\() -> ("BAD", "BAD", [], DurLow)) in
                let _ = query-db-clear-cancel db in
                case (cyc, can) of
                  (QueryCycle _, QueryCanceled) -> 0
                  _ -> 5
              _ -> 4
          _ -> 3
"#,
        4,
    );
    assert!(
        out.status.success(),
        "query_engine test failed (code {:?}):\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}
