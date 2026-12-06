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

    // Process 1: cold build populates on-disk query cache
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
