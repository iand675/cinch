//! Behavioral CLI port of test_builtin_test_runner.py (source-presence assertions removed).
#[path = "support/builtin_cli.rs"] mod support;
use support::*;
use std::{collections::BTreeSet, fs, process::Command, time::{Duration, Instant}};
#[test]
fn test_all_return_types_private_tests_io_and_leak_check() {
    let s = Suite::new(); let source = s.source("Math.cinch", &(s.effect_test() + r#"
module Math where
  import Data.Int
  import Data.Bool
  import Data.Result
  import Data.String
  import Effect.Test (Check, assert, assert-eq)
  export add
  add :: Int -> Int -> Int
  add x y = x + y
  #[test_only]
  expected-sum :: Int
  expected-sum = 42
  #[test]
  test-int :: Unit -> Int
  test-int () = if add 20 22 == expected-sum then 0 else 1
  #[test]
  #[tag("fast")]
  test-bool :: Unit -> Bool
  test-bool () = add 2 3 == 5
  #[test(tag = "fast")]
  test-unit :: Unit -> Unit
  test-unit () = ()
  #[test]
  test-result :: Unit -> Result String Unit
  test-result () = if add 1 1 == 2 then Ok () else Err "bad math"
  #[test]
  test-check :: Unit -> Check
  test-check () = assert-eq "sum" (add 10 5) 15
  #[test]
  test-check-list :: Unit -> List Check
  test-check-list () = [assert "pos" (add 1 2 == 3), assert-eq "eq" (add 4 5) 9]
  #[test(tag = "io")]
  test-io :: forall r. using (io :: Io r) => Unit ->{IO r} Int
  test-io () = case ioWrite (string-to-bytes "hello from io test\n") of
    _ -> 0
"#));
    let p = s.run(&[], "test", &["--clang", &clang(), "-j", "4", "--leak-check"], &source, "math"); p.code(0); p.has("7 tests run: 7 passed, 0 failed");
    for name in ["test-int", "test-bool", "test-unit", "test-result", "test-check", "test-check-list", "test-io"] { p.has(&format!("Math.{name}")); }
}
#[test]
fn test_list_filter_expressions_ignored_and_partitions() {
    let s = Suite::new(); let source = s.source("Suite.cinch", r#"module Alpha where
  import Data.Bool
  #[test(tag = "fast")]
  t-one :: Unit -> Bool
  t-one () = True
  #[test(tag = "slow", serial)]
  t-two :: Unit -> Bool
  t-two () = True
  #[test]
  #[ignore="waiting on upstream"]
  t-ignored :: Unit -> Bool
  t-ignored () = True
module Beta where
  import Data.Bool
  #[test(tag = "fast")]
  t-three :: Unit -> Bool
  t-three () = True
  #[test(should_fail)]
  t-four :: Unit -> Unit
  t-four () = ()
"#);
    let p = s.run(&[], "test", &["--list-json"], &source, "suite"); p.code(0); let doc = p.json(); assert_eq!(doc.get_i64("count"), Some(5));
    let by_name = |name| rows(&doc, "tests").iter().find(|r| r.get_str("name") == Some(name)).unwrap();
    assert_eq!(by_name("Alpha.t-ignored").get_bool("ignored"), Some(true)); assert_eq!(by_name("Alpha.t-ignored").get_str("ignore_reason"), Some("waiting on upstream"));
    assert_eq!(by_name("Alpha.t-two").get_bool("serial"), Some(true)); assert_eq!(field(by_name("Alpha.t-two"), "tags").as_array().unwrap()[0].as_str(), Some("slow")); assert_eq!(by_name("Beta.t-four").get_bool("should_fail"), Some(true));
    let p = s.run(&[], "test", &["--list", "-E", "module(Alpha) and not tag(slow) and not ignored()"], &source, "suite"); p.code(0); p.has("Alpha.t-one"); for name in ["Alpha.t-two", "Alpha.t-ignored", "Beta.t-three"] { p.lacks(name); }
    let p = s.run(&[], "test", &["--list", "-E", "all() - tag(fast)"], &source, "suite"); p.code(0); p.lacks("Alpha.t-one"); p.lacks("Beta.t-three"); p.has("Alpha.t-two"); p.has("Beta.t-four");
    let names = |d: &cinch_bootstrap::json::Json| -> BTreeSet<String> { rows(d, "tests").iter().map(|r| r.get_str("name").unwrap().to_owned()).collect() };
    let p1 = s.run(&[], "test", &["--list-json", "--partition", "count:1/2"], &source, "suite"); p1.code(0);
    let p2 = s.run(&[], "test", &["--list-json", "--partition", "count:2/2"], &source, "suite"); p2.code(0);
    let a = names(&p1.json()); let b = names(&p2.json()); assert!(a.is_disjoint(&b)); assert_eq!(a.union(&b).cloned().collect::<BTreeSet<_>>(), names(&doc));
    let p = s.run(&[], "test", &["--clang", &clang(), "--run-ignored", "only"], &source, "suite"); p.code(0); p.has("1 tests run: 1 passed, 0 failed"); p.has("Alpha.t-ignored");
}
#[test]
fn test_isolation_should_fail_failures_junit_and_json_reports() {
    let s = Suite::new(); let source = s.source("Isolation.cinch", &(s.effect_test() + r#"
module Isolation where
  import Data.Result
  import Data.String (string-to-bytes)
  import Effect.Test (Check, assert-eq)
  #[test]
  test-ok :: Unit -> Bool
  test-ok () = True
  #[test]
  test-fail-result :: Unit -> Result String Unit
  test-fail-result () = Err "boom-result-reason"
  #[test]
  test-fail-check :: Unit -> Check
  test-fail-check () = assert-eq "arith" 3 (1 + 1)
  #[test(should_fail = "expected-failure-marker")]
  test-expected-failure :: forall r. using (io :: Io r) => Unit ->{IO r} Int
  test-expected-failure () = case ioWrite (string-to-bytes "expected-failure-marker\n") of
    _ -> 1
  #[test(should_fail)]
  test-unexpected-success :: Unit -> Int
  test-unexpected-success () = 0
  #[test]
  #[ignore("deferred")]
  test-skipped :: Unit -> Bool
  test-skipped () = False
"#));
    let junit = s.path("junit.xml"); let json = s.path("report.json");
    let p = s.run(&[], "test", &["--clang", &clang(), "-j", "3", "--junit", junit.to_str().unwrap(), "--json-report", json.to_str().unwrap()], &source, "iso"); p.code(1);
    for message in ["5 tests run: 2 passed, 3 failed, 1 skipped", "boom-result-reason", "FAIL [arith]: expected 3, got 2", "expected failure, but test exited 0"] { p.has(message); }
    // Inspect the emitted root element, not arbitrary attributes in nested testcases.
    let xml = fs::read_to_string(junit).unwrap(); let start = xml.find("<testsuite ").expect("JUnit testsuite root"); let end = start + xml[start..].find('>').unwrap(); let root = &xml[start..end];
    for attribute in ["tests=\"6\"", "failures=\"3\"", "skipped=\"1\""] { assert!(root.contains(attribute), "{xml}"); }
    let report = s.report("report.json"); let summary = field(&report, "summary"); for (key, expected) in [("run", 5), ("passed", 2), ("failed", 3), ("skipped", 1)] { assert_eq!(summary.get_i64(key), Some(expected)); }
}
#[test]
fn test_timeout_and_flaky_retries() {
    let s = Suite::new(); let source = s.source("Timing.cinch", &format!(r#"module Timing where
  import Data.Path (path-from-string)
  import Data.String (string-to-bytes, string-from-bytes, string-compare)
  import Effect.Fs (fs-read, fs-write)
  spin :: Int ->{{Diverge}} Int
  spin n = spin (n + 1)
  #[test(timeout = 150)]
  test-hang :: Unit ->{{Diverge}} Int
  test-hang () = spin 0
  #[test(retries = 2)]
  test-flaky :: forall r. using (io :: Io r) => Unit ->{{IO r}} Int
  test-flaky () =
    let p = path-from-string "{}" in
    case fs-read p of
      Err _ -> case fs-write p (string-to-bytes "1") of _ -> 1
      Ok b -> 0
"#, s.path("attempts.txt").display()));
    // Positional filters follow the source; raw invocation preserves that CLI contract.
    let invoke = |name: &str, prefix: &str| s.raw(&["test", "--clang", &clang(), s.runtime.to_str().unwrap(), s.path(prefix).to_str().unwrap(), source.to_str().unwrap(), name]);
    let p = invoke("test-flaky", "timing"); p.code(0); for m in ["FLAKY", "(try 2/3)", "1 passed (1 flaky)"] { p.has(m); }
    let start = Instant::now(); let p = invoke("test-hang", "timing_to"); p.code(1); p.has("TIMEOUT"); p.has("1 timed out"); assert!(start.elapsed() < Duration::from_secs(15), "timed-out test did not terminate promptly");
}
#[test]
fn test_release_elimination_and_test_boundary_enforcement() {
    let s = Suite::new(); let bad = s.source("BadBoundary.cinch", "module BadBoundary where\n  #[test_only]\n  secret-helper :: Int -> Int\n  secret-helper x = x + 99\n  main :: Int\n  main = secret-helper 1\n");
    let p = s.run(&[], "build", &["--clang", &clang()], &bad, "bad_build"); assert_ne!(p.code, 0); assert!(s.diagnostics("bad_build", &p).contains("cannot reference test-only definition"));
    let source = s.source("ProdApp.cinch", r#"module ProdApp where
  import Algebra.Semigroup
  import Data.String (string-to-bytes)
  compute :: Int -> Int
  compute x = x * 2 + 1
  #[test_only]
  test-only-sentinel-helper :: String
  test-only-sentinel-helper = "SENTINEL_TEST_ONLY_SECRET_9911"
  #[cfg(test)]
  cfg-test-sentinel-helper :: String
  cfg-test-sentinel-helper = "SENTINEL_CFG_TEST_SECRET_7733"
  #[test]
  test-compute-works :: forall r. using (io :: Io r) => Unit ->{IO r} Int
  test-compute-works () =
    case ioWrite (string-to-bytes (test-only-sentinel-helper <> cfg-test-sentinel-helper <> "SENTINEL_TEST_CASE_SECRET_8822")) of
      _ -> if compute 20 == 41 then 0 else 1
  main :: Int
  main = if compute 20 == 41 then 0 else 1
"#);
    let p = s.run(&["--release"], "build", &["--clang", &clang()], &source, "prod_release"); p.code(0);
    let ir = fs::read_to_string(s.path("prod_release.ll")).unwrap(); let executable = fs::read(s.path("prod_release.exe")).unwrap();
    for forbidden in ["SENTINEL_TEST_ONLY_SECRET_9911", "SENTINEL_CFG_TEST_SECRET_7733", "SENTINEL_TEST_CASE_SECRET_8822", "test-compute-works", "test-only-sentinel-helper", "cfg-test-sentinel-helper"] { assert!(!ir.contains(forbidden), "{forbidden} survived release IR"); assert!(!executable.windows(forbidden.len()).any(|w| w == forbidden.as_bytes()), "{forbidden} survived release executable"); }
    run(&mut Command::new(s.path("prod_release.exe")), s.temp.path(), Duration::from_secs(30)).code(0);
    let p = s.run(&[], "test", &["--clang", &clang()], &source, "prod_test"); p.code(0); p.has("1 tests run: 1 passed, 0 failed"); p.has("ProdApp.test-compute-works");
}
#[test]
fn test_help_and_fail_fast() {
    let s = Suite::new(); let p = s.raw(&["test", "--help"]); p.code(0); for m in ["Usage:", "--filter-expr", "--junit"] { p.has(m); }
    let source = s.source("FailFast.cinch", r#"module FailFast where
  import Data.Bool
  #[test]
  a-first-fail :: Unit -> Bool
  a-first-fail () = False
  #[test]
  b-second-never-runs :: Unit -> Bool
  b-second-never-runs () = True
  #[test]
  c-third-never-runs :: Unit -> Bool
  c-third-never-runs () = True
"#);
    let p = s.run(&[], "test", &["--clang", &clang(), "-j", "1", "--fail-fast"], &source, "ff"); p.code(1); p.has("FailFast.a-first-fail"); p.has("1 tests run: 0 passed, 1 failed"); p.lacks("FailFast.b-second-never-runs"); p.lacks("FailFast.c-third-never-runs");
}
