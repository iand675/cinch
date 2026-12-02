//! Behavioral CLI port of test_builtin_bench_runner.py.
#[path = "support/builtin_cli.rs"] mod support;
use support::*;
use std::fs;
#[test]
fn test_help_flag() { let s = Suite::new(); let p = s.raw(&["bench", "--help"]); p.code(0); for m in ["cinch bench", "--save-baseline", "--html-report"] { p.has(m); } }
#[test]
fn test_direct_bencher_criterion_group_reports_and_leak_check() {
    let s = Suite::new(); let source = s.source("FibBench.cinch", r#"module FibBench where
  import Data.Int
  import Data.Nat
  import Data.List
  import Effect.Benchmark
  export fib-iter
  fib-iter-go :: Nat -> Int -> Int -> Int
  fib-iter-go n a b = if n == 0 then a else fib-iter-go (saturating-sub n 1) b (a + b)
  fib-iter :: Nat -> Int
  fib-iter n = fib-iter-go n 0 1
  #[bench_only]
  bench-input-n :: Nat
  bench-input-n = 25
  #[bench(group = "fib", tag = "fast", throughput_elements = 25)]
  bench-direct :: Unit -> Int
  bench-direct () = fib-iter (black-box bench-input-n)
  #[bench(group = "fib", tag = "bencher")]
  bench-with-bencher :: forall r. using (io :: Io r) => Bencher ->{IO r} BenchOutcome
  bench-with-bencher b =
    let n = bench-input-n in
    bench-iter-pure (bencher-with-throughput (ThroughputBytes 64) b) (\() -> fib-iter (black-box n))
  #[bench(tag = "batched")]
  bench-batched :: forall r. using (io :: Io r) => Bencher ->{IO r} BenchOutcome
  bench-batched b =
    bench-iter-batched-pure b SmallInput (\() -> bench-input-n) (\n -> fib-iter n)
  #[bench(tag = "suite")]
  bench-criterion-group :: forall r. using (io :: Io r) => Criterion ->{IO r} List BenchOutcome
  bench-criterion-group c =
    let g = group-with-throughput (ThroughputElements 1) (benchmark-group c "scaling") in
    group-bench-inputs g "fib" [("10", 10), ("20", 20)] (\b n ->
      bench-iter-pure b (\() -> fib-iter (black-box n)))
  #[bench]
  #[ignore("slow benchmark")]
  bench-ignored :: Unit -> Int
  bench-ignored () = fib-iter 40
"#);
    fs::write(&source, s.effect_benchmark() + "\n" + &fs::read_to_string(&source).unwrap()).unwrap();
    let p = s.run(&[], "bench", &["--list-json"], &source, "fib"); p.code(0); let doc = p.json(); assert_eq!(doc.get_i64("count"), Some(5));
    let by_name = |name| rows(&doc, "benchmarks").iter().find(|r| r.get_str("name") == Some(name)).unwrap();
    assert_eq!(by_name("FibBench.bench-direct").get_str("kind"), Some("direct")); assert_eq!(by_name("FibBench.bench-direct").get_str("group"), Some("fib")); assert_eq!(by_name("FibBench.bench-with-bencher").get_str("kind"), Some("bencher")); assert_eq!(by_name("FibBench.bench-criterion-group").get_str("kind"), Some("criterion-group")); assert_eq!(by_name("FibBench.bench-ignored").get_bool("ignored"), Some(true));
    let p = s.run(&[], "bench", &["--list", "-E", "group(fib) and not tag(bencher)"], &source, "fib"); p.code(0); p.has("FibBench.bench-direct"); p.lacks("FibBench.bench-with-bencher");
    let json = s.path("report.json"); let csv = s.path("report.csv"); let html = s.path("report.html");
    let p = s.run(&[], "bench", &["--clang", &clang(), "--quick", "--warm-up-time", "30", "--measurement-time", "80", "--sample-size", "12", "--nresamples", "80", "--leak-check", "--json-report", json.to_str().unwrap(), "--csv-report", csv.to_str().unwrap(), "--html-report", html.to_str().unwrap()], &source, "fib"); p.code(0);
    for m in ["5 benchmarks measured", "1 skipped", "fib/FibBench.bench-direct", "scaling/fib/10", "scaling/fib/20", "thrpt:", "R^2"] { p.has(m); }
    let report = s.report("report.json"); assert_eq!(report.get_i64("schema"), Some(1)); assert_eq!(field(&report, "summary").get_i64("benchmarks"), Some(5)); assert_eq!(field(&report, "summary").get_i64("skipped"), Some(1));
    let benchmarks = rows(&report, "benchmarks"); for name in ["fib/FibBench.bench-direct", "scaling/fib/10", "scaling/fib/20"] { assert!(benchmarks.iter().any(|b| b.get_str("name") == Some(name))); }
    for b in benchmarks { assert!(b.get_i64("samples").unwrap() >= 12); assert!(b.get_i64("total_iterations").unwrap() > 0); let median = field(b, "median"); assert!(number(field(median, "lower_ns")) <= number(field(median, "upper_ns"))); }
    // Fixture names contain no CSV delimiters; all records must still have the header's width.
    let csv = fs::read_to_string(csv).unwrap(); let mut lines = csv.lines(); let header: Vec<_> = lines.next().unwrap().split(',').collect(); assert!(header.contains(&"median_ns")); assert!(header.contains(&"r_squared")); let records: Vec<_> = lines.filter(|line| !line.is_empty()).collect(); assert_eq!(records.len(), 5); for line in records { assert_eq!(line.split(',').count(), header.len(), "{line}"); }
    let html = fs::read_to_string(html).unwrap(); for m in ["Cinch Criterion Benchmark Report", "<svg", "scaling/fib/20"] { assert!(html.contains(m)); }
}
#[test]
fn test_baseline_save_compare_and_fail_on_regression() {
    let s = Suite::new(); let fast = "module RegBench where\n  import Data.Nat\n  spin :: Nat -> Nat -> Nat\n  spin n acc = if n == 0 then acc else spin (saturating-sub n 1) (acc + 1)\n  #[bench]\n  bench-work :: Unit -> Nat\n  bench-work () = spin 2000 0\n";
    let source = s.source("RegBench.cinch", fast); let baseline = s.path("baselines");
    let invoke = |mode: &[&str]| { let mut args = vec!["--clang".into(), clang(), "--quick".into(), "--warm-up-time".into(), "20".into(), "--measurement-time".into(), "60".into(), "--sample-size".into(), "15".into(), "--nresamples".into(), "80".into(), "--baseline-dir".into(), baseline.to_str().unwrap().into()]; args.extend(mode.iter().map(|s| s.to_string())); s.run(&[], "bench", &args.iter().map(String::as_str).collect::<Vec<_>>(), &source, "reg") };
    invoke(&["--save-baseline", "main"]).code(0); assert!(baseline.join("main.json").is_file());
    fs::write(&source, fast.replace("spin 2000 0", "spin 60000 0")).unwrap(); let p = invoke(&["--baseline", "main", "--fail-on-regression"]); p.code(3); p.has("Performance has regressed");
}
#[test]
fn test_release_elimination_and_bench_boundary() {
    let s = Suite::new(); let source = s.source("Prod.cinch", r#"module Prod where
  import Data.Int
  #[bench_only]
  secret-bench-marker :: String
  secret-bench-marker = "BENCH_ONLY_SECRET_SHOULD_NOT_SURVIVE"
  #[cfg(bench)]
  bench-helper :: Int -> Int
  bench-helper x = x + 1
  #[bench]
  bench-add :: Unit -> Int
  bench-add () = bench-helper 41
  main :: Int
  main = 0
"#);
    let ir = s.path("prod.ll"); let p = s.raw(&["--release", "--emit-ir-only", source.to_str().unwrap(), ir.to_str().unwrap()]); p.code(0); let ir = fs::read_to_string(ir).unwrap(); for forbidden in ["BENCH_ONLY_SECRET_SHOULD_NOT_SURVIVE", "bench-helper", "bench-add"] { assert!(!ir.contains(forbidden)); }
    let bad = s.source("BadProd.cinch", "module BadProd where\n  import Data.Int\n  #[bench_only]\n  helper :: Int\n  helper = 99\n  main :: Int\n  main = helper\n"); let p = s.run(&[], "build", &["--clang", &clang()], &bad, "bad_build"); assert_ne!(p.code, 0); assert!(s.diagnostics("bad_build", &p).contains("bench-only"));
}
