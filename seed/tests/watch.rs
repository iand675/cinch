//! End-to-end integration tests for Watchman-class file watching (`Effect.Watch`)
//! and the `cinch watch` reload-on-save CLI.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn cinch_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_cinch"))
}

fn temp_project(label: &str) -> PathBuf {
    let n = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch_watch_it_{label}_{}_{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp project");
    dir
}

#[test]
fn cinch_watch_query_cli_returns_clock_and_matches() {
    let root = temp_project("query");
    fs::write(root.join("Alpha.cinch"), "module Alpha where\n  x = 1\n").unwrap();
    fs::write(root.join("notes.txt"), "not a cinch source\n").unwrap();

    let out = Command::new(cinch_bin())
        .args([
            "watch",
            "query",
            root.to_str().unwrap(),
            "--suffix",
            "cinch",
            "--sync-ms",
            "1000",
            "--json",
        ])
        .output()
        .expect("run cinch watch query");

    assert!(
        out.status.success(),
        "cinch watch query failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let json: serde_json::Value =
        serde_json::from_str(stdout.trim()).expect("valid watch query json");
    assert_eq!(json["is_fresh_instance"], true);
    assert!(json["clock"].as_str().unwrap_or("").starts_with("c:"));
    let events = json["events"].as_array().expect("events array");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["path"], "Alpha.cinch");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cinch_watch_check_reloads_on_save_through_error_and_recovery() {
    let root = temp_project("check_reload");
    let main_file = root.join("Main.cinch");
    fs::write(
        &main_file,
        "module Main where\n  val :: Int\n  val = 10\n  main :: Int\n  main = val\n",
    )
    .unwrap();

    let mut child = Command::new(cinch_bin())
        .args([
            "watch",
            "check",
            main_file.to_str().unwrap(),
            "--settle-ms",
            "20",
            "--max-cycles",
            "3",
            "--timeout-ms",
            "10000",
            "--json",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cinch watch check");

    let mut reader = BufReader::new(child.stdout.take().expect("piped stdout"));
    let mut events: Vec<serde_json::Value> = Vec::new();

    // Read ready + cycle 1 (OK).
    for _ in 0..2 {
        let mut line = String::new();
        reader.read_line(&mut line).expect("read line");
        events.push(serde_json::from_str(line.trim()).expect("valid json line"));
    }
    assert_eq!(events[0]["event"], "ready");
    assert_eq!(events[1]["event"], "reload");
    assert_eq!(events[1]["cycle"], 1);
    assert_eq!(events[1]["status"], "ok");

    // Save 1: introduce a type error via atomic rename (editor save).
    let tmp1 = root.join(".Main.cinch.tmp");
    fs::write(
        &tmp1,
        "module Main where\n  val :: Int\n  val = \"not an int\"\n  main :: Int\n  main = val\n",
    )
    .unwrap();
    fs::rename(&tmp1, &main_file).unwrap();

    let mut line2 = String::new();
    reader.read_line(&mut line2).expect("read cycle 2");
    let ev2: serde_json::Value = serde_json::from_str(line2.trim()).expect("cycle 2 json");
    assert_eq!(ev2["cycle"], 2);
    assert_eq!(ev2["status"], "error");

    // Save 2: fix the type error -> clean reload!
    std::thread::sleep(Duration::from_millis(40));
    fs::write(
        &main_file,
        "module Main where\n  val :: Int\n  val = 42\n  main :: Int\n  main = val\n",
    )
    .unwrap();

    let mut line3 = String::new();
    reader.read_line(&mut line3).expect("read cycle 3");
    let ev3: serde_json::Value = serde_json::from_str(line3.trim()).expect("cycle 3 json");
    assert_eq!(ev3["cycle"], 3);
    assert_eq!(ev3["status"], "ok");

    let status = child.wait().expect("wait watch check");
    assert!(status.success(), "watch check exited with {status}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn effect_watch_stdlib_runs_natively_in_cinch_program() {
    let root = temp_project("effect_watch_stdlib");
    let watched_dir = root.join("watched");
    fs::create_dir_all(&watched_dir).unwrap();
    fs::write(watched_dir.join("Init.cinch"), "module Init where\n").unwrap();

    let prog_path = root.join("Main.cinch");
    let watched_escaped = watched_dir.to_str().unwrap().replace('\\', "\\\\");
    let source = format!(
        r#"module Main where
  import Algebra.Semigroup
  import Data.Bytes
  import Data.Int
  import Data.Option
  import Data.Path
  import Data.Result
  import Data.String
  import Effect.Fs
  import Effect.Watch
  import Text.Scan (string-index-of)

  foreign import ccall "write" raw-c-write :: I32 -> I64 -> I64 ->{{Global, IO}} I64

  #[inline(never)]
  hold-bytes :: forall a. Bytes -> a -> a
  hold-bytes b res =
    let _ = bytes-len b in
    res

  println :: String ->{{Global, IO}} Unit
  println s =
    let bs = string-to-bytes (s <> "\n") in
    let _ = hold-bytes bs (raw-c-write 1 (bytes-data bs) (bytes-len-i64 bs)) in
    ()

  main :: Unit ->{{Global, IO, IO r}} Int
  main u =
    let root-dir = "{watched_escaped}" in
    let cfg = WatchConfig
          {{ settle-ms = 15
          , max-settle-ms = 150
          , ignore-unchanged-content = True
          , use-default-ignores = True
          , load-project-config = True
          }} in
    case watch-open root-dir cfg of
      Err e ->
        let _ = println ("open failed: " <> watch-error-message e) in
        1
      Ok w ->
        case watch-clock w of
          Err e ->
            let _ = watch-close w in
            2
          Ok c0 ->
            let _ = println ("clock0=" <> watch-clock-text c0) in
            let _ = (with (io = newIO ()) in
              ignore (fs-write (path-from-string (root-dir <> "/Live.cinch")) (string-to-bytes "module Live where\n"))) in
            case watch-sync w 2000 of
              Err e ->
                let _ = watch-close w in
                3
              Ok c1 ->
                let _ = println ("clock1=" <> watch-clock-text c1) in
                case watch-query-since w c0 (watch-filter-suffix "cinch") of
                  Err e ->
                    let _ = watch-close w in
                    4
                  Ok batch ->
                    let js = watch-batch-json batch in
                    let _ = println ("batch=" <> js) in
                    let _ = watch-close w in
                    case string-index-of "Live.cinch" js of
                      Some _ -> 0
                      None -> 5
"#
    );
    fs::write(&prog_path, source).unwrap();

    let out = Command::new(cinch_bin())
        .args(["run", prog_path.to_str().unwrap()])
        .output()
        .expect("run Effect.Watch Cinch program");

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "Effect.Watch Cinch program failed (status {:?}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(stdout.contains("clock0=c:"), "stdout: {stdout}");
    assert!(stdout.contains("Live.cinch"), "stdout: {stdout}");

    let _ = fs::remove_dir_all(&root);
}
