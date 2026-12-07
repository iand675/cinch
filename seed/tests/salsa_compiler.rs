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
    std::fs::write(
        dir.join("Cinch.Host.cinch"),
        "module Cinch.Host where\n  export host-triple, host-os, host-arch, host-libc, compiler-epoch\n  host-triple :: String\n  host-triple = \"x86_64-unknown-linux-gnu\"\n  host-os :: String\n  host-os = \"linux\"\n  host-arch :: String\n  host-arch = \"x86_64\"\n  host-libc :: String\n  host-libc = \"glibc\"\n  compiler-epoch :: String\n  compiler-epoch = \"test-epoch\"\n",
    )
    .expect("write Cinch.Host.cinch");

    for file in [
        "Cinch.Ast.cinch",
        "Cinch.Ast.Codec.cinch",
        "Cinch.Report.cinch",
        "Cinch.Document.cinch",
        "Cinch.PackedBody.cinch",
        "Cinch.Interface.cinch",
        "Cinch.Target.cinch",
        "Cinch.LoweringScope.cinch",
        "Cinch.Parallel.cinch",
        "Cinch.Parse.Type.cinch",
        "Cinch.Parse.Token.cinch",
        "Cinch.Parse.Pattern.cinch",
        "Cinch.Parse.Expr.cinch",
        "Cinch.Parse.Pragma.cinch",
        "Cinch.Parse.Decl.cinch",
        "Cinch.Parse.cinch",
        "Cinch.Query.Types.cinch",
        "Cinch.Query.ItemTree.cinch",
        "Cinch.Query.Db.cinch",
        "Cinch.Query.Compiler.cinch",
        "Cinch.Query.Persist.cinch",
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
    let src = r#"module Main where
  import Algebra.Semigroup
  import Cinch.LoweringScope (LoweringScope, LoweringLocal, LoweringWhole, lowering-scope-name)
  import Cinch.Query.Types (DurLow, QueryOutcome, QueryHitFast, QueryHitGreen, QueryBackdated, QueryRecomputed)
  import Cinch.Query.Compiler
  import Data.Option (Option, Some, None)
  import Data.Result (Result, Ok, Err)
  import Effect.Concurrent.Atomic (Atomic, SeqCst, atomic-new, atomic-load, atomic-fetch-add)

  outcome-ok :: forall a. QueryOutcome a -> Bool
  outcome-ok out = case out of
    QueryHitFast _ -> True
    QueryHitGreen _ -> True
    QueryBackdated _ -> True
    QueryRecomputed _ -> True
    _ -> False

  main :: Unit ->{IO r, MVar, Diverge} Int
  main _ =
    let db = compiler-db-new 64 in
    let checks-a = atomic-new (0 :: U64) in
    let checks-b = atomic-new (0 :: U64) in
    let emits-b-local = atomic-new (0 :: U64) in
    let emits-b-whole = atomic-new (0 :: U64) in

    let src-a0 = "module A where\n  helper :: Int -> Int\n  helper x = x + 1\n  spec magic :: Int\n  spec magic = 7\n" in
    let src-b0 = "module B where\n  import A\n  main-b :: Int\n  main-b = helper 10\n" in

    -- 1. Cold build of A and B
    let _ = compiler-db-set-file db "A" src-a0 DurLow in
    let _ = compiler-db-set-file db "B" src-b0 DurLow in
    let r-ca0 = compiler-db-check-module db "A" [] (\s _ -> let _ = atomic-fetch-add checks-a (1 :: U64) SeqCst in Ok ("checked-a:" <> s)) in
    let r-cb0 = compiler-db-check-module db "B" ["A"] (\s _ -> let _ = atomic-fetch-add checks-b (1 :: U64) SeqCst in Ok ("checked-b:" <> s)) in
    let r-eb0 = compiler-db-emit-ir db "B" ["A"] LoweringLocal (\sc s -> let _ = atomic-fetch-add emits-b-local (1 :: U64) SeqCst in Ok (lowering-scope-name sc <> ":" <> s)) in
    let r-ew0 = compiler-db-emit-ir db "B" ["A"] LoweringWhole (\sc s -> let _ = atomic-fetch-add emits-b-whole (1 :: U64) SeqCst in Ok (lowering-scope-name sc <> ":" <> s)) in
    if not (outcome-ok r-ca0 && outcome-ok r-cb0 && outcome-ok r-eb0 && outcome-ok r-ew0) then 10 else
    if atomic-load checks-a SeqCst /= (1 :: U64) || atomic-load checks-b SeqCst /= (1 :: U64) then 11 else
    if atomic-load emits-b-local SeqCst /= (1 :: U64) || atomic-load emits-b-whole SeqCst /= (1 :: U64) then 12 else

    -- 2. Whitespace + comment-only edit in A -> ItemTree(A) AND BodyMap(A) cut off!
    let src-a1 = "-- leading comment\n\nmodule A where\n\n  -- another comment\n  helper :: Int -> Int\n  helper x = x + 1\n\n  spec magic :: Int\n  spec magic = 7\n" in
    let _ = compiler-db-set-file db "A" src-a1 DurLow in
    let r-ca1 = compiler-db-check-module db "A" [] (\s _ -> let _ = atomic-fetch-add checks-a (1 :: U64) SeqCst in Ok ("checked-a:" <> s)) in
    let r-cb1 = compiler-db-check-module db "B" ["A"] (\s _ -> let _ = atomic-fetch-add checks-b (1 :: U64) SeqCst in Ok ("checked-b:" <> s)) in
    let r-eb1 = compiler-db-emit-ir db "B" ["A"] LoweringLocal (\sc s -> let _ = atomic-fetch-add emits-b-local (1 :: U64) SeqCst in Ok (lowering-scope-name sc <> ":" <> s)) in
    if not (outcome-ok r-ca1 && outcome-ok r-cb1 && outcome-ok r-eb1) then 20 else
    if atomic-load checks-a SeqCst /= (1 :: U64) then 21 else
    if atomic-load checks-b SeqCst /= (1 :: U64) then 22 else
    if atomic-load emits-b-local SeqCst /= (1 :: U64) then 23 else

    -- 3. Opaque body-only edit in A (`x + 1` -> `x + 99`):
    --    A re-checks (checks-a == 2), while ItemTree(A) cuts off early so
    --    B stays GREEN with ZERO re-checks (checks-b == 1) and ZERO re-emissions
    --    under LoweringLocal (emits-b-local == 1), while LoweringWhole DOES re-emit (emits-b-whole == 2)!
    let src-a2 = "module A where\n  helper :: Int -> Int\n  helper x = x + 99\n  spec magic :: Int\n  spec magic = 7\n" in
    let _ = compiler-db-set-file db "A" src-a2 DurLow in
    let r-ca2 = compiler-db-check-module db "A" [] (\s _ -> let _ = atomic-fetch-add checks-a (1 :: U64) SeqCst in Ok ("checked-a:" <> s)) in
    let r-cb2 = compiler-db-check-module db "B" ["A"] (\s _ -> let _ = atomic-fetch-add checks-b (1 :: U64) SeqCst in Ok ("checked-b:" <> s)) in
    let r-eb2 = compiler-db-emit-ir db "B" ["A"] LoweringLocal (\sc s -> let _ = atomic-fetch-add emits-b-local (1 :: U64) SeqCst in Ok (lowering-scope-name sc <> ":" <> s)) in
    let r-ew2 = compiler-db-emit-ir db "B" ["A"] LoweringWhole (\sc s -> let _ = atomic-fetch-add emits-b-whole (1 :: U64) SeqCst in Ok (lowering-scope-name sc <> ":" <> s)) in
    if not (outcome-ok r-ca2 && outcome-ok r-cb2 && outcome-ok r-eb2 && outcome-ok r-ew2) then 30 else
    if atomic-load checks-a SeqCst /= (2 :: U64) then 31 else
    if atomic-load checks-b SeqCst /= (1 :: U64) then 32 else
    if atomic-load emits-b-local SeqCst /= (1 :: U64) then 33 else
    if atomic-load emits-b-whole SeqCst /= (2 :: U64) then 34 else

    -- 4. VisTransparent edit in A (`spec magic = 7` -> `spec magic = 42`):
    --    ItemTree(A) MUST change -> B MUST re-check (checks-b == 2) and re-emit (emits-b-local == 2)!
    let src-a3 = "module A where\n  helper :: Int -> Int\n  helper x = x + 99\n  spec magic :: Int\n  spec magic = 42\n" in
    let _ = compiler-db-set-file db "A" src-a3 DurLow in
    let r-cb3 = compiler-db-check-module db "B" ["A"] (\s _ -> let _ = atomic-fetch-add checks-b (1 :: U64) SeqCst in Ok ("checked-b:" <> s)) in
    let r-eb3 = compiler-db-emit-ir db "B" ["A"] LoweringLocal (\sc s -> let _ = atomic-fetch-add emits-b-local (1 :: U64) SeqCst in Ok (lowering-scope-name sc <> ":" <> s)) in
    if not (outcome-ok r-cb3 && outcome-ok r-eb3) then 40 else
    if atomic-load checks-b SeqCst /= (2 :: U64) then 41 else
    if atomic-load emits-b-local SeqCst /= (2 :: U64) then 42 else

    -- 5. Signature edit in A (`helper :: Int -> Int` -> `helper :: Nat -> Nat`):
    --    ItemTree(A) MUST change -> B MUST re-check (checks-b == 3) and re-emit (emits-b-local == 3)!
    let src-a4 = "module A where\n  helper :: Nat -> Nat\n  helper x = x + 99\n  spec magic :: Int\n  spec magic = 42\n" in
    let _ = compiler-db-set-file db "A" src-a4 DurLow in
    let r-cb4 = compiler-db-check-module db "B" ["A"] (\s _ -> let _ = atomic-fetch-add checks-b (1 :: U64) SeqCst in Ok ("checked-b:" <> s)) in
    let r-eb4 = compiler-db-emit-ir db "B" ["A"] LoweringLocal (\sc s -> let _ = atomic-fetch-add emits-b-local (1 :: U64) SeqCst in Ok (lowering-scope-name sc <> ":" <> s)) in
    if not (outcome-ok r-cb4 && outcome-ok r-eb4) then 50 else
    if atomic-load checks-b SeqCst /= (3 :: U64) then 51 else
    if atomic-load emits-b-local SeqCst /= (3 :: U64) then 52 else
    0
"#;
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
        r#"module Main where
  import Algebra.Semigroup
  import Cinch.LoweringScope (LoweringLocal)
  import Cinch.Query.Persist (query-cache-build-module)
  import Data.Result (Result, Ok, Err)
  import Data.String (string-to-bytes)
  import Effect.Concurrent.Atomic (SeqCst, atomic-new, atomic-load, atomic-fetch-add)
  import Text.Show (int-to-string)
  import Data.Int (int-from-i64)
  import Data.Machine (wrapping-u64-to-i64)

  u64-str :: U64 -> String
  u64-str u = int-to-string (int-from-i64 (wrapping-u64-to-i64 u))

  run-build :: forall r. using (io :: Io r) => Unit ->{IO r, IO, MVar, Diverge} Int
  run-build _ =
    let cache = "salsa.query-cache.json" in
    let file-a = "ModA.cinch" in
    let file-b = "ModB.cinch" in
    let checks = atomic-new (0 :: U64) in
    let emits = atomic-new (0 :: U64) in
    case query-cache-build-module
           cache
           file-b
           [file-a]
           LoweringLocal
           (\s _ -> let _ = atomic-fetch-add checks (1 :: U64) SeqCst in Ok ("chk:" <> s))
           (\_ s -> let _ = atomic-fetch-add emits (1 :: U64) SeqCst in Ok ("ir:" <> s)) of
      Err msg ->
        let _ = ioWrite (string-to-bytes ("ERR:" <> msg <> "\n")) in
        1
      Ok _ ->
        let c = u64-str (atomic-load checks SeqCst) in
        let e = u64-str (atomic-load emits SeqCst) in
        let _ = ioWrite (string-to-bytes ("checks=" <> c <> ",emits=" <> e <> "\n")) in
        0

  main :: Unit ->{IO r, IO, MVar, Diverge} Int
  main _ = with (io = newIO ()) in run-build ()
"#,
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
        "module ModA where\n  helper :: Int -> Int\n  helper x = x + 1\n  spec magic :: Int\n  spec magic = 7\n",
    )
    .unwrap();
    std::fs::write(
        &file_b,
        "module ModB where\n  import ModA\n  entry :: Int\n  entry = helper 10\n",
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
        "module ModA where\n  helper :: Int -> Int\n  helper x = x + 999\n  spec magic :: Int\n  spec magic = 7\n",
    )
    .unwrap();
    assert_eq!(run_proc("process2_opaque_body_cutoff"), "checks=0,emits=0");

    // Process 3 (fresh OS process): VisTransparent `spec` edit in ModA -> ModB MUST re-check & re-emit!
    std::fs::write(
        &file_a,
        "module ModA where\n  helper :: Int -> Int\n  helper x = x + 999\n  spec magic :: Int\n  spec magic = 42\n",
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
    let src = r#"module Main where
  import Algebra.Semigroup
  import Cinch.LoweringScope (LoweringLocal)
  import Cinch.Query.Types (DurLow, QueryOutcome, QueryHitFast, QueryHitGreen, QueryBackdated, QueryRecomputed)
  import Cinch.Query.Compiler
  import Data.Option (Option, Some, None)
  import Data.Result (Result, Ok, Err)
  import Effect.Concurrent (par-map-scope)
  import Effect.Concurrent.Atomic (SeqCst, atomic-new, atomic-load, atomic-fetch-add)

  outcome-ok :: forall a. QueryOutcome a -> Bool
  outcome-ok out = case out of
    QueryHitFast _ -> True
    QueryHitGreen _ -> True
    QueryBackdated _ -> True
    QueryRecomputed _ -> True
    _ -> False

  burn :: Nat -> Nat -> Nat
  burn n acc = if n == 0 then acc else burn (n - 1) (acc + n)

  run-all :: forall r. using (io :: Io r) => Unit ->{Async r, Cancel r, MVar, Diverge} Int
  run-all _ =
    let db = compiler-db-new 256 in
    let deps = ["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7"] in
    let _ = compiler-db-set-file db "D0" "module D0 where\n  fn0 :: Int -> Int\n  fn0 x = x + 1\n" DurLow in
    let _ = compiler-db-set-file db "D1" "module D1 where\n  fn1 :: Int -> Int\n  fn1 x = x + 1\n" DurLow in
    let _ = compiler-db-set-file db "D2" "module D2 where\n  fn2 :: Int -> Int\n  fn2 x = x + 2\n" DurLow in
    let _ = compiler-db-set-file db "D3" "module D3 where\n  fn3 :: Int -> Int\n  fn3 x = x + 3\n" DurLow in
    let _ = compiler-db-set-file db "D4" "module D4 where\n  fn4 :: Int -> Int\n  fn4 x = x + 4\n" DurLow in
    let _ = compiler-db-set-file db "D5" "module D5 where\n  fn5 :: Int -> Int\n  fn5 x = x + 5\n" DurLow in
    let _ = compiler-db-set-file db "D6" "module D6 where\n  fn6 :: Int -> Int\n  fn6 x = x + 6\n" DurLow in
    let _ = compiler-db-set-file db "D7" "module D7 where\n  fn7 :: Int -> Int\n  fn7 x = x + 7\n" DurLow in
    let _ = compiler-db-set-file db "Entry" "module Entry where\n  main-e :: Int\n  main-e = 0\n" DurLow in
    let _ = compiler-db-set-file db "Shared" "module Shared where\n  sh :: Int -> Int\n  sh x = x + 1\n" DurLow in

    -- 1. Cold check with 8 parallel deps (exercises parMap dep parsing)
    let checks = atomic-new (0 :: U64) in
    let r0 = compiler-db-check-module db "Entry" deps (\s _ -> let _ = atomic-fetch-add checks (1 :: U64) SeqCst in Ok ("ok:" <> s)) in
    if not (outcome-ok r0) then 10 else
    let st0 = compiler-db-stats db in
    if atomic-load checks SeqCst /= (1 :: U64) then 11 else
    if st0.stats-reparse-count /= (9 :: U64) then 12 else

    -- 2. No-op set-file must NOT bump revision or dirty flag
    let _ = compiler-db-clear-dirty db in
    let rev-before = compiler-db-revision db in
    let noop = compiler-db-set-file db "D0" "module D0 where\n  fn0 :: Int -> Int\n  fn0 x = x + 1\n" DurLow in
    if noop || compiler-db-revision db /= rev-before || compiler-db-is-dirty db then 20 else

    -- 3. Opaque body edit in D0 ONLY -> ONLY D0 re-parses (+1), D1..D7 untouched, Entry stays GREEN!
    let _ = compiler-db-set-file db "D0" "module D0 where\n  fn0 :: Int -> Int\n  fn0 x = x + 999\n" DurLow in
    let r1 = compiler-db-check-module db "Entry" deps (\s _ -> let _ = atomic-fetch-add checks (1 :: U64) SeqCst in Ok ("ok:" <> s)) in
    if not (outcome-ok r1) then 30 else
    let st1 = compiler-db-stats db in
    if atomic-load checks SeqCst /= (1 :: U64) then 31 else
    if st1.stats-reparse-count /= (10 :: U64) then 32 else

    -- 4. 4-thread singleflight deduplication on cold module "Shared"
    let sf-checks = atomic-new (0 :: U64) in
    let mk-task :: Unit ->{MVar, Diverge} Result String String
        mk-task _ =
          case compiler-db-check-module db "Shared" [] (\s _ ->
                 let _ = burn 50000 0 in
                 let _ = atomic-fetch-add sf-checks (1 :: U64) SeqCst in
                 Ok ("shared:" <> s)) of
            QueryRecomputed v -> Ok v
            QueryHitFast v -> Ok v
            QueryHitGreen v -> Ok v
            QueryBackdated v -> Ok v
            _ -> Err "unexpected" in
    let tasks :: List (Unit ->{MVar, Diverge} Result String String)
        tasks = [mk-task, mk-task, mk-task, mk-task] in
    case par-map-scope tasks of
      Err _ -> 40
      Ok _ ->
        if atomic-load sf-checks SeqCst /= (1 :: U64) then 41 else

        -- 5. Snapshot + restore: projs starts empty, compiler-db-body-hash must re-project on demand!
        let snap = compiler-db-snapshot db in
        let db2 = compiler-db-restore 256 snap in
        let _ = compiler-db-set-file db2 "D0" "module D0 where\n  fn0 :: Int -> Int\n  fn0 x = x + 999\n" DurLow in
        if compiler-db-is-dirty db2 then 50 else
        case compiler-db-body-hash db2 "D0" "fn0" of
          QueryHitFast (Some _) -> 0
          _ -> 51

  main :: Unit ->{Async r, Cancel r, MVar, Diverge} Int
  main _ = with (io = newIO ()) in run-all ()
"#;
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

    let base_src = "module Main where\n  main :: Int\n  main = 42\n";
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
    let commented_src = "-- header comment\n\nmodule Main where\n  -- inline comment\n  main :: Int\n  main = 42\n\n";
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
    fs::write(&main_file, "module Main where\n  main :: Int\n  main = 77\n").unwrap();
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
    fs::write(&main_file, "module Main where\n  main :: Int\n  main = \"bad\"\n").unwrap();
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
    fs::write(&main_file, "module Main where\n  main :: Int\n  main = 77\n").unwrap();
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
    fs::write(&main_file, "-- comment\nmodule Main where\n  main :: Int\n  main = 77\n").unwrap();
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
        "module Entry where\n  answer :: Int\n  answer = 42\n",
    )
    .unwrap();

    let src = format!(
        r#"module Main where
  import Algebra.Semigroup
  import Cinch.LoweringScope (LoweringScope, LoweringModule)
  import Cinch.Query.Persist (query-cache-build-module-for-epoch)
  import Effect.Concurrent.Atomic (atomic-new, atomic-load, atomic-fetch-add, SeqCst)
  import Data.Path (path-from-string)
  import Data.Result (Result, Ok, Err)
  import Data.String (string-to-bytes)
  import Effect.Fs (fs-write)

  run-test :: forall r. using (io :: Io r) => Unit ->{{IO r, MVar, Diverge}} Int
  run-test _ =
    let entry = "{entry}" in
    let cache = "{cache}" in
    let checks = atomic-new (0 :: U64) in
    let emits = atomic-new (0 :: U64) in
    let ok-check :: String -> List String ->{{MVar, Diverge}} Result String String
        ok-check s _ =
          let _ = atomic-fetch-add checks (1 :: U64) SeqCst in
          Ok ("ok:" <> s) in
    let ok-emit :: LoweringScope -> String ->{{MVar, Diverge}} Result String String
        ok-emit _ s =
          let _ = atomic-fetch-add emits (1 :: U64) SeqCst in
          Ok ("IR:" <> s) in
    -- 1. Cold build under epoch "e1"
    case query-cache-build-module-for-epoch "e1" cache entry [] LoweringModule ok-check ok-emit of
      Err _ -> 10
      Ok _ ->
        if atomic-load checks SeqCst /= (1 :: U64) || atomic-load emits SeqCst /= (1 :: U64) then 11 else
        -- 2. Edit source + failing check-fn must NOT call emit-fn and must NOT pollute cache
        case fs-write (path-from-string entry) (string-to-bytes "module Entry where\n  answer :: Int\n  answer = 999\n") of
          Err _ -> 12
          Ok _ ->
            let bad-check :: String -> List String ->{{MVar, Diverge}} Result String String
                bad-check _ _ =
                  let _ = atomic-fetch-add checks (1 :: U64) SeqCst in
                  Err "type error boom" in
            case query-cache-build-module-for-epoch "e1" cache entry [] LoweringModule bad-check ok-emit of
              Ok _ -> 20
              Err msg ->
                if msg /= "type error boom" then 21 else
                if atomic-load emits SeqCst /= (1 :: U64) then 22 else
                -- 3. Revert source -> still hits clean persisted cache from step 1!
                case fs-write (path-from-string entry) (string-to-bytes "module Entry where\n  answer :: Int\n  answer = 42\n") of
                  Err _ -> 23
                  Ok _ ->
                    case query-cache-build-module-for-epoch "e1" cache entry [] LoweringModule ok-check ok-emit of
                      Err _ -> 30
                      Ok _ ->
                        if atomic-load checks SeqCst /= (2 :: U64) || atomic-load emits SeqCst /= (1 :: U64) then 31 else
                        -- 4. Different epoch "e2" cleanly misses and recomputes!
                        case query-cache-build-module-for-epoch "e2" cache entry [] LoweringModule ok-check ok-emit of
                          Err _ -> 40
                          Ok _ ->
                            if atomic-load checks SeqCst /= (3 :: U64) || atomic-load emits SeqCst /= (2 :: U64) then 41 else 0

  main :: Unit ->{{IO r, MVar, Diverge}} Int
  main _ = with (io = newIO ()) in run-test ()
"#,
        entry = entry_path.display(),
        cache = cache_path.display()
    );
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


