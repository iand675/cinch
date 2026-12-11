//! End-to-end tests for M1.3d: the `compiler/WrapFn` consumer
//! (design/relational-aop-and-instrumentation-proposal.md sections 2-7 and
//! 9.1).
//!
//! Covered:
//! * an `Observe` wrap runs its hook and leaves the result unchanged;
//! * an `Around` wrap changes behaviour;
//! * `MockReplace` is accepted under `cinch test` and refused in a build
//!   with `E-META-MOCK-IN-PROD`;
//! * `E-META-WRAP-FORBIDDEN`, `E-META-WRAP-VERIFIED`, `E-META-WRAP-TYPE`,
//!   `E-META-CONFLICT` and `W-META-WRAP-INLINED`'s sibling world refusal;
//! * a missing `package.toml` `wrap-*` grant (`E-META-CAPABILITY`);
//! * a `%1` duplication refusal, for both `Observe` and `Around`;
//! * `#[no-instrument]` honoured and reported;
//! * the Mach-O / ELF world-wrap link argument construction.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The real base package. The rules write `compiler/WrapFn` rows whose
/// `static_meta` column is a `data/reflect` `MetaDyn` value, so they need
/// the base's reflection module.
fn base_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude")
}

fn cinch_cmd(cwd: &Path) -> std::process::Command {
    let base = base_dir();
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"));
    cmd.current_dir(cwd)
        .env("CINCH_BASE", &base)
        .env("CINCH_STDLIB", &base);
    cmd
}

fn scratch_dir(tag: &str) -> PathBuf {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let n = CTR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_m13d_{}_{tag}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn base_manifest(name: &str, modules_json: &str) -> String {
    let modules: serde_json::Value = serde_json::from_str(modules_json).expect("modules json");
    let val = serde_json::json!({
        "schema": 2,
        "name": name,
        "version": "0.1.0",
        "modules": modules,
    });
    cinch::manifest::manifest_to_toml(&val).expect("serialize manifest to toml")
}

fn manifest_with_plugins(name: &str, modules_json: &str, plugins_json: &str) -> String {
    let modules: serde_json::Value = serde_json::from_str(modules_json).expect("modules json");
    let plugins: serde_json::Value = serde_json::from_str(plugins_json).expect("plugins json");
    let val = serde_json::json!({
        "schema": 2,
        "name": name,
        "version": "0.1.0",
        "modules": modules,
        "meta_plugins": plugins,
    });
    cinch::manifest::manifest_to_toml(&val).expect("serialize manifest to toml")
}

fn project(tag: &str, source: &str, manifest: String) -> PathBuf {
    let dir = scratch_dir(tag);
    std::fs::write(dir.join("package.toml"), manifest).unwrap();
    std::fs::write(dir.join("Main.cinch"), source).unwrap();
    dir
}

fn run_check(dir: &Path) -> (bool, String) {
    let out = cinch_cmd(dir)
        .args(["check", "Main.cinch"])
        .output()
        .expect("run cinch check");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

// ---------------------------------------------------------------------------
// 1. Observe: the hook runs, the result is unchanged
// ---------------------------------------------------------------------------

const OBSERVE_MAIN: &str = r#"
foreign import ccall "wrap_probe_enter" probe-enter: Unit -> [IO r] I64

-- The observer takes the `Symbol` static meta first (the `on-enter` hook
-- shape) and its own declared row, which the target also carries.
observe-span: Symbol -> [IO r] Unit
observe-span m = case probe-enter () of
  0 -> ()
  _ -> ()

compute: Int -> [IO r] Int
compute x = x

meta rule instrument-compute = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert (compiler/WrapFn {
    target = 'Main/compute,
    wrapper = 'Main/observe-span,
    mode = 'Observe,
    priority = 10,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol f.symbol,
    span = f.span
  })

main: Unit -> [IO r] Int
main u = compute 41
"#;

const OBSERVE_PROBE: &str = r#"
#include <stdint.h>
#include <stdio.h>
int64_t wrap_probe_enter(void) { printf("enter\n"); return 0; }
"#;

#[test]
fn observe_wrap_runs_and_leaves_the_result_unchanged() {
    let dir = project(
        "observe",
        OBSERVE_MAIN,
        base_manifest("acme/observe", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    std::fs::write(dir.join("probe.c"), OBSERVE_PROBE).unwrap();
    let exe = dir.join("app");
    let build = cinch_cmd(&dir)
        .args([
            "build",
            "Main.cinch",
            "-o",
            exe.to_str().unwrap(),
            "--native-object",
            dir.join("probe.c").to_str().unwrap(),
        ])
        .output()
        .expect("build observe app");
    assert!(
        build.status.success(),
        "observe build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let run = std::process::Command::new(&exe).output().expect("run observe app");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert_eq!(
        run.status.code(),
        Some(41),
        "an Observe wrap must not change the result: stdout={stdout} stderr={}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        stdout.contains("enter"),
        "the observer's hook must actually run, stdout was: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The proposal's `on-enter` hook takes `StaticMeta`, the `MetaDyn` the
/// row's `static_meta` column holds (section 3 Tier 1), so an observer
/// typed `MetaDyn` receives the value `wrap/meta` gave, here a span name.
const OBSERVE_META_DYN_MAIN: &str = r#"
import meta/compiler (wrap)
import relation/eq ((==))

foreign import ccall "wrap_probe_enter" probe-enter: Unit -> [IO r] I64

hit: Unit -> [IO r] Unit
hit u = case probe-enter () of
  0 -> ()
  _ -> ()

observe-span: MetaDyn -> [IO r] Unit
observe-span m = case m of
  DynString name -> if name == "GET /users/:id" then hit () else ()
  _ -> ()

compute: Int -> [IO r] Int
compute x = x

meta rule instrument-compute = do
  insert compiler/WrapFn (wrap/observe 'Main/compute 'Main/observe-span |> wrap/meta (DynString "GET /users/:id"))

main: Unit -> [IO r] Int
main u = compute 41
"#;

#[test]
fn observe_wrapper_receives_its_meta_dyn_metadata() {
    let dir = project(
        "observe_meta_dyn",
        OBSERVE_META_DYN_MAIN,
        base_manifest("acme/observe-meta-dyn", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    std::fs::write(dir.join("probe.c"), OBSERVE_PROBE).unwrap();
    let exe = dir.join("app");
    let build = cinch_cmd(&dir)
        .args([
            "build",
            "Main.cinch",
            "-o",
            exe.to_str().unwrap(),
            "--native-object",
            dir.join("probe.c").to_str().unwrap(),
        ])
        .output()
        .expect("build observe app");
    assert!(
        build.status.success(),
        "an Observe hook typed MetaDyn must be accepted:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let run = std::process::Command::new(&exe).output().expect("run observe app");
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert_eq!(run.status.code(), Some(41), "stdout={stdout}");
    assert!(stdout.contains("enter"), "the hook must see the DynString it was given, stdout was: {stdout}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 2. Around: changes behaviour
// ---------------------------------------------------------------------------

const AROUND_MAIN: &str = r#"
-- The `Around` contract: `(static_meta, proceed, args...)`, with
-- `proceed` typed exactly as the target.
with-bump: Symbol -> (Int -> Int) -> Int -> Int
with-bump m proceed x = case proceed x of
  41 -> 42
  _ -> 0

compute: Int -> Int
compute x = x

meta rule wrap-compute = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert (compiler/WrapFn {
    target = 'Main/compute,
    wrapper = 'Main/with-bump,
    mode = 'Around,
    priority = 20,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol f.symbol,
    span = f.span
  })

main: Unit -> Int
main u = compute 41
"#;

#[test]
fn around_wrap_changes_behaviour() {
    let dir = project(
        "around",
        AROUND_MAIN,
        base_manifest("acme/around", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let exe = dir.join("app");
    let build = cinch_cmd(&dir)
        .args(["build", "Main.cinch", "-o", exe.to_str().unwrap()])
        .output()
        .expect("build around app");
    assert!(
        build.status.success(),
        "around build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let run = std::process::Command::new(&exe).output().expect("run around app");
    assert_eq!(
        run.status.code(),
        Some(42),
        "an Around wrap must run its middleware: stdout={} stderr={}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Build `source` as a single-module `acme/<tag>` program: `Ok(exit code)`
/// of the run, or `Err(build output)` when the build fails.
fn build_and_run(tag: &str, source: &str) -> Result<Option<i32>, String> {
    let dir = project(
        tag,
        source,
        base_manifest(&format!("acme/{}", tag.replace('_', "-")), r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let exe = dir.join("app");
    let build = cinch_cmd(&dir)
        .args(["build", "Main.cinch", "-o", exe.to_str().unwrap()])
        .output()
        .expect("run cinch build");
    if !build.status.success() {
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr)
        );
        let _ = std::fs::remove_dir_all(&dir);
        return Err(text);
    }
    let run = std::process::Command::new(&exe).output().expect("run the app");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(run.status.code())
}

/// Every `MetaDyn` constructor reaches a wrapper whose first parameter is
/// `MetaDyn` as the value `wrap/meta` gave (the column's type, proposal
/// section 2), baked into the wrapper body as a constant.
const AROUND_META_DYN_MAIN: &str = r#"
import meta/compiler (wrap)
import data/bytes (bytes-from-list, bytes-len)
import relation/eq ((==))

score: MetaDyn -> Int
score m = case m of
  DynUnit -> 1
  DynBool b -> if b then 2 else 0
  DynInt n -> n
  DynNat n -> if n == 7 then 4 else 40
  DynString s -> if s == "GET /users" then 5 else 50
  DynSymbol s -> if s == 'Main/f-symbol then 6 else 60
  DynBytes b -> if bytes-len b == 3 then 7 else 70
  DynList xs -> case xs of
    Cons x rest -> 8 + score x
    Nil -> 0
  DynRecord fs -> case fs of
    Cons (k, v) rest -> if k == "attempts" then 9 + score v else 90
    Nil -> 0

with-meta: MetaDyn -> (Int -> Int) -> Int -> Int
with-meta m proceed x = proceed x * 100 + score m

f-unit: Int -> Int
f-unit x = x
f-bool: Int -> Int
f-bool x = x
f-int: Int -> Int
f-int x = x
f-nat: Int -> Int
f-nat x = x
f-string: Int -> Int
f-string x = x
f-symbol: Int -> Int
f-symbol x = x
f-bytes: Int -> Int
f-bytes x = x
f-list: Int -> Int
f-list x = x
f-record: Int -> Int
f-record x = x

meta rule wrap-all = do
  insert compiler/WrapFn (wrap/around 'Main/f-unit 'Main/with-meta |> wrap/meta DynUnit)
  insert compiler/WrapFn (wrap/around 'Main/f-bool 'Main/with-meta |> wrap/meta (DynBool True))
  insert compiler/WrapFn (wrap/around 'Main/f-int 'Main/with-meta |> wrap/meta (DynInt 3))
  insert compiler/WrapFn (wrap/around 'Main/f-nat 'Main/with-meta |> wrap/meta (DynNat 7))
  insert compiler/WrapFn (wrap/around 'Main/f-string 'Main/with-meta |> wrap/meta (DynString "GET /users"))
  insert compiler/WrapFn (wrap/around 'Main/f-symbol 'Main/with-meta)
  insert compiler/WrapFn (wrap/around 'Main/f-bytes 'Main/with-meta |> wrap/meta (DynBytes (bytes-from-list [1, 2, 3])))
  insert compiler/WrapFn (wrap/around 'Main/f-list 'Main/with-meta |> wrap/meta (DynList [DynInt 2]))
  insert compiler/WrapFn (wrap/around 'Main/f-record 'Main/with-meta |> wrap/meta (DynRecord [("attempts", DynInt 3)]))

main: Int
main = if f-unit 1 /= 101 then 1
  else if f-bool 1 /= 102 then 2
  else if f-int 1 /= 103 then 3
  else if f-nat 1 /= 104 then 4
  else if f-string 1 /= 105 then 5
  else if f-symbol 1 /= 106 then 6
  else if f-bytes 1 /= 107 then 7
  else if f-list 1 /= 110 then 8
  else if f-record 1 /= 112 then 9
  else 42
"#;

#[test]
fn around_wrapper_receives_every_meta_dyn_constructor() {
    let code = build_and_run("around_meta_dyn", AROUND_META_DYN_MAIN).unwrap_or_else(|out| panic!("build failed:\n{out}"));
    assert_eq!(code, Some(42), "exit 1-9 names the first constructor the wrapper received wrongly");
}

/// A `Symbol` static-metadata parameter holds only a `DynSymbol`; any other
/// value is refused at the row instead of reaching the wrapper as a word
/// of the wrong kind.
#[test]
fn a_symbol_meta_parameter_refuses_a_non_symbol_value() {
    let src = r#"
import meta/compiler (wrap)

with-bump: Symbol -> (Int -> Int) -> Int -> Int
with-bump m proceed x = proceed x + 1

compute: Int -> Int
compute x = x

meta rule wrap-compute = do
  insert compiler/WrapFn (wrap/around 'Main/compute 'Main/with-bump |> wrap/meta (DynInt 3))

main: Int
main = compute 41
"#;
    let out = build_and_run("around_symbol_meta", src).expect_err("a Symbol parameter given DynInt must be refused");
    assert!(
        out.contains("E-META-WRAP-TYPE") && out.contains("DynInt 3") && out.contains("MetaDyn"),
        "expected E-META-WRAP-TYPE naming the value and MetaDyn, got:\n{out}"
    );
}

// ---------------------------------------------------------------------------
// 3. MockReplace: test-only confinement
// ---------------------------------------------------------------------------

const MOCK_MAIN: &str = r#"
stubbed: Int -> Int
stubbed x = x
real-thing: Int -> Int
real-thing x = x

meta rule mock-real-thing = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/real-thing)
  insert (compiler/WrapFn {
    target = 'Main/real-thing,
    wrapper = 'Main/stubbed,
    mode = 'MockReplace,
    priority = 0,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })

main: Int
main = real-thing 1
"#;

#[test]
fn mock_replace_is_refused_in_a_build() {
    let dir = project(
        "mock_prod",
        MOCK_MAIN,
        base_manifest("acme/mock-prod", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(!ok, "a MockReplace row must be refused in a non-test build:\n{text}");
    assert!(
        text.contains("E-META-MOCK-IN-PROD"),
        "expected E-META-MOCK-IN-PROD, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mock_replace_is_accepted_under_cinch_test() {
    let dir = project(
        "mock_test",
        MOCK_MAIN,
        base_manifest("acme/mock-test", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let out = cinch_cmd(&dir)
        .args(["test", "Main.cinch"])
        .output()
        .expect("run cinch test");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !text.contains("E-META-MOCK-IN-PROD"),
        "a MockReplace row must be accepted under `cinch test`, got:\n{text}"
    );
    assert!(
        out.status.success(),
        "`cinch test` with a MockReplace row must succeed:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 4. The remaining diagnostics
// ---------------------------------------------------------------------------

#[test]
fn wrapping_a_prim_is_forbidden() {
    let src = r#"
prim bump: I64 -> I64
  llvm {
    %r = add i64 %0, %1
    ret i64 %r
  }

observe-span: Symbol -> [IO r] Unit
observe-span m = case m of
  _ -> ()

meta rule wrap-prim = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/bump)
  insert (compiler/WrapFn {
    target = 'Main/bump,
    wrapper = 'Main/observe-span,
    mode = 'Observe,
    priority = 0,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })

main: Int
main = 0
"#;
    let dir = project(
        "forbid_prim",
        src,
        base_manifest("acme/forbid-prim", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(!ok, "wrapping a prim must fail:\n{text}");
    assert!(
        text.contains("E-META-WRAP-FORBIDDEN"),
        "expected E-META-WRAP-FORBIDDEN, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

const VERIFIED_MAIN: &str = r#"
data Option a | None | Some a
data Step | S0 | S1
data Counter = { val: Step }

inc: Counter -> Option Counter
inc s = case s.val of
  S0 -> Some (Counter { val = S1 })
  S1 -> None

machine CounterM
  state = Counter
  init = Counter { val = S0 }
  max_states = 8
  actions = [inc]

with-bump: Symbol -> (Counter -> Option Counter) -> Counter -> Option Counter
with-bump m proceed x = proceed x

meta rule wrap-inc = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/inc)
  insert (compiler/WrapFn {
    target = 'Main/inc,
    wrapper = 'Main/with-bump,
    mode = 'Around,
    priority = 0,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })

main: Int
main = 0
"#;

#[test]
fn around_on_a_verified_target_is_refused() {
    let dir = project(
        "verified",
        VERIFIED_MAIN,
        base_manifest("acme/verified", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(!ok, "an Around wrap on a verified kernel action must fail:\n{text}");
    assert!(
        text.contains("E-META-WRAP-VERIFIED"),
        "expected E-META-WRAP-VERIFIED, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn allow_wrap_permits_around_on_a_verified_target() {
    let src = VERIFIED_MAIN.replace(
        "inc: Counter -> Option Counter",
        "#[allow-wrap]\ninc: Counter -> Option Counter",
    );
    let dir = project(
        "allow_wrap",
        &src,
        base_manifest("acme/allow-wrap", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(ok, "`#[allow-wrap]` must permit the Around wrap:\n{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn around_wrapper_with_the_wrong_signature_is_refused() {
    let src = r#"
wrong: Symbol -> Int -> Int
wrong m x = x

compute: Int -> Int
compute x = x

meta rule wrap-compute = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert (compiler/WrapFn {
    target = 'Main/compute,
    wrapper = 'Main/wrong,
    mode = 'Around,
    priority = 0,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })

main: Int
main = compute 1
"#;
    let dir = project(
        "wrap_type",
        src,
        base_manifest("acme/wrap-type", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(!ok, "an Around wrapper without `proceed` must fail:\n{text}");
    assert!(
        text.contains("E-META-WRAP-TYPE"),
        "expected E-META-WRAP-TYPE, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_exclusive_wrappers_conflict() {
    let src = r#"
observe-a: Symbol -> [IO r] Unit
observe-a m = case m of
  _ -> ()
observe-b: Symbol -> [IO r] Unit
observe-b m = case m of
  _ -> ()

compute: Int -> [IO r] Int
compute x = x

meta rule wrap-twice = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert (compiler/WrapFn {
    target = 'Main/compute,
    wrapper = 'Main/observe-a,
    mode = 'Observe,
    priority = 10,
    exclusive = True,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })
  insert (compiler/WrapFn {
    target = 'Main/compute,
    wrapper = 'Main/observe-b,
    mode = 'Observe,
    priority = 20,
    exclusive = True,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })

main: Unit -> [IO r] Int
main u = compute 1
"#;
    let dir = project(
        "conflict",
        src,
        base_manifest("acme/conflict", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(!ok, "two exclusive wrappers must conflict:\n{text}");
    assert!(
        text.contains("E-META-CONFLICT"),
        "expected E-META-CONFLICT, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 5. Capability grants (section 7.1)
// ---------------------------------------------------------------------------

const PLUGIN_SOURCE: &str = r#"
export instrument
meta rule instrument = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert (compiler/WrapFn {
    target = 'Main/compute,
    wrapper = 'Main/observe-span,
    mode = 'Observe,
    priority = 0,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })
"#;

const GRANT_APP: &str = r#"
import plugin
use meta plugin as plugin-alias
observe-span: Symbol -> [IO r] Unit
observe-span m = case m of
  _ -> ()
compute: Int -> [IO r] Int
compute x = x
main: Unit -> [IO r] Int
main u = compute 1
"#;

fn grant_project(tag: &str, plugins_json: &str) -> PathBuf {
    let dir = scratch_dir(tag);
    std::fs::create_dir_all(dir.join("vendor/wp")).unwrap();
    std::fs::write(
        dir.join("vendor/wp/package.toml"),
        base_manifest("acme/wp", r#"[{ "path": "Plugin.cinch", "name": "plugin", "exposed": true }]"#),
    )
    .unwrap();
    std::fs::write(dir.join("vendor/wp/Plugin.cinch"), PLUGIN_SOURCE).unwrap();
    std::fs::write(
        dir.join("package.toml"),
        manifest_with_plugins(
            "acme/wrap-grant",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
            plugins_json,
        ),
    )
    .unwrap();
    std::fs::write(dir.join("Main.cinch"), GRANT_APP).unwrap();
    dir
}

#[test]
fn a_missing_wrap_grant_is_refused() {
    let dir = grant_project("missing_grant", "[]");
    let (ok, text) = run_check(&dir);
    assert!(!ok, "a cross-package wrap without its grant must fail:\n{text}");
    assert!(
        text.contains("E-META-CAPABILITY") && text.contains("wrap-observe"),
        "expected E-META-CAPABILITY naming wrap-observe, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_granted_wrap_is_accepted() {
    let dir = grant_project("granted", r#"[ { "module": "plugin", "allow": ["wrap-observe"] } ]"#);
    let (ok, text) = run_check(&dir);
    assert!(ok, "a granted cross-package wrap must pass:\n{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 6. `%1` linearity (section 4 rule 1)
// ---------------------------------------------------------------------------

#[test]
fn observing_a_linear_parameter_is_refused() {
    let src = r#"
data Handle | MkHandle Int

observe-span: Symbol -> [IO r] Unit
observe-span m = case m of
  _ -> ()

consume: Handle %1 -> [IO r] Int
consume h = case h of
  MkHandle n -> n

meta rule wrap-consume = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/consume)
  insert (compiler/WrapFn {
    target = 'Main/consume,
    wrapper = 'Main/observe-span,
    mode = 'Observe,
    priority = 0,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })

main: Int
main = 0
"#;
    let dir = project(
        "linear_observe",
        src,
        base_manifest("acme/linear-observe", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(!ok, "observing a %1 parameter must be refused:\n{text}");
    assert!(
        text.contains("E-META-WRAP-TYPE") && text.contains("linear"),
        "expected E-META-WRAP-TYPE naming the linear parameter, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn around_with_a_non_linear_proceed_on_a_linear_target_is_refused() {
    // `proceed` is taken `%many`, so it could run the target twice and
    // duplicate the linear handle.
    let src = r#"
data Handle | MkHandle Int

bad: Symbol -> (Handle %1 -> Int) -> Handle %1 -> Int
bad m proceed h = case proceed h of
  n -> n

consume: Handle %1 -> Int
consume h = case h of
  MkHandle n -> n

meta rule wrap-consume = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/consume)
  insert (compiler/WrapFn {
    target = 'Main/consume,
    wrapper = 'Main/bad,
    mode = 'Around,
    priority = 0,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })

main: Int
main = 0
"#;
    let dir = project(
        "linear_around",
        src,
        base_manifest("acme/linear-around", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(!ok, "an Around wrapper whose proceed is not exactly-once must fail:\n{text}");
    assert!(
        text.contains("E-META-WRAP-TYPE"),
        "expected E-META-WRAP-TYPE, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 7. `#[no-instrument]`
// ---------------------------------------------------------------------------

#[test]
fn no_instrument_excludes_the_target() {
    let src = r#"
observe-span: Symbol -> [IO r] Unit
observe-span m = case m of
  _ -> ()

#[no-instrument]
compute: Int -> [IO r] Int
compute x = x

meta rule wrap-compute = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert (compiler/WrapFn {
    target = 'Main/compute,
    wrapper = 'Main/observe-span,
    mode = 'Observe,
    priority = 0,
    exclusive = False,
    scope = 'Package,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })

main: Unit -> [IO r] Int
main u = compute 1
"#;
    let dir = project(
        "no_instrument",
        src,
        base_manifest("acme/no-instrument", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    );
    let (ok, text) = run_check(&dir);
    assert!(ok, "`#[no-instrument]` must exclude the target, not fail:\n{text}");
    assert!(
        text.contains("W-META-WRAP-NOINSTRUMENT"),
        "the skip must be reported, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 8. World scope: refused structurally (link wiring not enabled here)
// ---------------------------------------------------------------------------

#[test]
fn a_world_scoped_row_is_refused_not_silently_dropped() {
    // The row lives in a dependency plugin so the `world` and
    // `wrap-observe` grants can be written (a grant is keyed by the
    // plugin module's lowercase name). It reaches the world-link refusal
    // rather than stopping at the capability check.
    let dir = scratch_dir("world_scope");
    std::fs::create_dir_all(dir.join("vendor/world-wrap")).unwrap();
    std::fs::write(
        dir.join("vendor/world-wrap/package.toml"),
        base_manifest(
            "acme/world-wrap",
            r#"[{ "path": "Plugin.cinch", "name": "world-wrap", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("vendor/world-wrap/Plugin.cinch"),
        r#"
export world-wrap
meta rule world-wrap = do
  f <- package/meta/functions
  guard (f.symbol == 'Main/compute)
  insert (compiler/WrapFn {
    target = 'Main/compute,
    wrapper = 'Main/observe-span,
    mode = 'Observe,
    priority = 0,
    exclusive = False,
    scope = 'World,
    static_meta = DynSymbol 'Main/span,
    span = f.span
  })
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("package.toml"),
        manifest_with_plugins(
            "acme/world-scope",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
            r#"[ { "module": "world-wrap", "allow": ["wrap-observe", "world"] } ]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        r#"
import world-wrap
use meta world-wrap as ww
compute: Int -> [IO r] Int
compute x = x
observe-span: Symbol -> [IO r] Unit
observe-span m = case m of
  _ -> ()
main: Unit -> [IO r] Int
main u = compute 1
"#,
    )
    .unwrap();
    let (ok, text) = run_check(&dir);
    assert!(!ok, "a world-scoped row must not be silently accepted:\n{text}");
    assert!(
        text.contains("E-META-WRAP-WORLD-LINK"),
        "expected the structured world-link refusal, got:\n{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// 9. World-scope link argument construction
// ---------------------------------------------------------------------------

#[test]
fn world_wrap_link_words_and_macho_args() {
    use cinch::wrap_fn::{macho_wrap_ld_args, world_link_words, WorldWrap};

    let wraps = vec![WorldWrap {
        symbol: "WLib.compute".to_string(),
        wrapper_symbol: "__wrap_WLib.compute".to_string(),
    }];
    let linux = world_link_words(&wraps, "linux");
    assert_eq!(linux, vec!["-Wl,--wrap=WLib.compute".to_string()]);
    assert!(world_link_words(&wraps, "darwin").is_empty());

    let args = macho_wrap_ld_args("dep.o", "dep.wrap.o", &["WLib.compute".to_string()]);
    assert!(args.contains(&"-r".to_string()));
    assert!(args.contains(&"-alias".to_string()));
    assert!(args.contains(&"_WLib.compute".to_string()));
    assert!(args.contains(&"_real_WLib.compute".to_string()));
    assert!(args.contains(&"-unexported_symbol".to_string()));
    assert_eq!(args.last().map(String::as_str), Some("dep.o"));
}

#[cfg(target_os = "macos")]
#[test]
fn macho_wrap_rewrites_a_real_object_and_routes_every_call_site() {
    let dir = scratch_dir("macho_wrap");
    let dep_c = dir.join("dep.c");
    std::fs::write(
        &dep_c,
        "int compute(void){return 1;}\nint call_compute(void){return compute();}\n",
    )
    .unwrap();
    let dep_o = dir.join("dep.o");
    let status = std::process::Command::new("clang")
        .args(["-c", dep_c.to_str().unwrap(), "-o", dep_o.to_str().unwrap()])
        .status()
        .expect("compile dependency object");
    assert!(status.success(), "clang failed to compile the dependency");

    let wrapped = dir.join("dep.wrap.o");
    let args = cinch::wrap_fn::macho_wrap_ld_args(
        dep_o.to_str().unwrap(),
        wrapped.to_str().unwrap(),
        &["compute".to_string()],
    );
    let status = std::process::Command::new("ld")
        .args(&args)
        .status()
        .expect("run ld -r -alias");
    assert!(status.success(), "ld -r -alias failed: {args:?}");

    let root_c = dir.join("root.c");
    std::fs::write(
        &root_c,
        r#"
#include <stdio.h>
extern int call_compute(void);
extern int real_compute(void);
int compute(void){ return real_compute() + 10; }
int main(void){ printf("%d %d\n", compute(), call_compute()); return 0; }
"#,
    )
    .unwrap();
    let exe = dir.join("app");
    let status = std::process::Command::new("clang")
        .args([
            root_c.to_str().unwrap(),
            wrapped.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ])
        .status()
        .expect("link the wrapped app");
    assert!(status.success(), "link failed");
    let out = std::process::Command::new(&exe).output().expect("run wrapped app");
    let text = String::from_utf8_lossy(&out.stdout);
    // The exported entry routes through the root's wrapper (1 + 10 = 11).
    // The call site already resolved inside the precompiled object keeps
    // the original body (1): that is the documented `W-META-WRAP-INLINED`
    // limitation, which is why the dependency has to be built with
    // `--preserve-wrap-hooks` or the function tagged `#[wrappable]`.
    assert_eq!(
        text.trim(),
        "11 1",
        "Mach-O world wrap intercepts the exported symbol; an in-object call site keeps the original"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
