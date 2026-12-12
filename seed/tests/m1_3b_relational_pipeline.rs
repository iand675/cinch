//! End-to-end integration tests for M1.3b:
//! 1. Intra-package 2-module mutually recursive SCC (`A <-> B`) parallel `.o` emission & link + cross-package cycle rejection.
//! 2. `CINCHPK1` (v1) `.cpk` binary artifacts (zero `.cinchif` on disk) + cross-package `world` union (`Artifact` under `build/artifacts/`).
//! 3. `incremental::Session` with `CINCHPK1` `.cpk`, zero `.cinchif`, and Salsa `query::Engine` memory/demand checks.
//! 4. SARIF 2.1.0 `--format sarif` (`codeFlows`, `fixes`) + `cinch meta graph` / `cinch meta diff` CLI subcommands.

use cinch::driver::incremental::Session;
use cinch::driver::query::{Durability, Engine, Query, Value};
use cinch::driver::{driver_opts, DriverOptions, Mode};
use cinch::interface::{Iface, IfaceRef, SCHEMA_VERSION};
use cinch::meta_tables::{MetaScope, TableId};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;

/// The real base package, set as `CINCH_BASE` before `driver::loaded_base()`
/// initializes in this test process. Rules use the base's reflection
/// builders (`module-path`), `string-to-bytes` for an artifact's `Bytes`
/// content, and list literals.
static BASE: LazyLock<PathBuf> = LazyLock::new(|| {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    unsafe {
        std::env::set_var("CINCH_BASE", &p);
        std::env::set_var("CINCH_STDLIB", &p);
    }
    p
});

fn draft03_base_dir() -> &'static Path {
    BASE.as_path()
}

fn cinch_cmd(cwd: &Path) -> std::process::Command {
    let base = draft03_base_dir();
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"));
    cmd.current_dir(cwd)
        .env("CINCH_BASE", base)
        .env("CINCH_STDLIB", base);
    cmd
}

fn scratch_dir(tag: &str) -> PathBuf {
    let _ = draft03_base_dir();
    static CTR: AtomicU64 = AtomicU64::new(0);
    let n = CTR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_m13b_{}_{tag}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn find_files_with_ext(root: &Path, ext: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|e| e.to_str()) == Some(ext) {
                found.push(p);
            }
        }
    }
    found
}

fn no_prelude_manifest(name: &str, modules_json: &str) -> String {
    manifest(name, modules_json, Some("none"))
}

/// A package that imports the base prelude, for fixtures whose rules use
/// its names.
fn base_manifest(name: &str, modules_json: &str) -> String {
    manifest(name, modules_json, None)
}

fn manifest(name: &str, modules_json: &str, prelude: Option<&str>) -> String {
    let modules: serde_json::Value = serde_json::from_str(modules_json).expect("modules json");
    let mut val = serde_json::json!({
        "schema": 2,
        "name": name,
        "version": "0.1.0",
        "modules": modules,
    });
    if let Some(p) = prelude {
        val["prelude"] = serde_json::Value::String(p.to_string());
    }
    cinch::manifest::manifest_to_toml(&val).expect("serialize manifest to toml")
}

#[test]
fn m1_3b_two_module_scc_parallel_object_emission_and_executable_link_and_cross_pkg_cycle_rejected() {
    let dir = scratch_dir("scc_e2e");
    std::fs::write(
        dir.join("package.toml"),
        no_prelude_manifest(
            "acme/scc-demo",
            r#"[
              { "path": "A.cinch", "name": "A", "exposed": true },
              { "path": "B.cinch", "name": "B", "exposed": true },
              { "path": "Main.cinch", "name": "Main", "exposed": true }
            ]"#,
        ),
    )
    .unwrap();

    // Mutually recursive intra-package SCC: `A` <-> `B` (`ping` calls `pong`, `pong` returns 0)
    std::fs::write(
        dir.join("A.cinch"),
        "\
import B
export ping
ping: Int -> Int
ping n = pong n
",
    )
    .unwrap();
    std::fs::write(
        dir.join("B.cinch"),
        "\
import A
export pong, bounce
bounce: Int -> Int
bounce n = ping n
pong: Int -> Int
pong n = n
",
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
import A
import B
main: Int
main = ping 0
",
    )
    .unwrap();

    // 1. Emit per-module objects for a library SCC (`A <-> B`, no `main`) via `Mode::EmitObject` (`per_module: true`),
    //    exercising parallel SCC `.o` emission + zero `.cinchif` on disk.
    let lib_dir = dir.join("scc_lib");
    std::fs::create_dir_all(lib_dir.join("build")).unwrap();
    std::fs::write(
        lib_dir.join("package.toml"),
        no_prelude_manifest(
            "acme/scc-lib",
            r#"[
              { "path": "A.cinch", "name": "A", "exposed": true },
              { "path": "B.cinch", "name": "B", "exposed": true }
            ]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        lib_dir.join("A.cinch"),
        "import B\nexport ping\nping: Int -> Int\nping n = pong n\n",
    )
    .unwrap();
    std::fs::write(
        lib_dir.join("B.cinch"),
        "import A\nexport pong, bounce\nbounce: Int -> Int\nbounce n = ping n\npong: Int -> Int\npong n = n\n",
    )
    .unwrap();
    let obj_out = lib_dir.join("build/scc_pkg.o");
    let opts = DriverOptions {
        per_module: true,
        no_stdlib_discovery: true,
        ..DriverOptions::default()
    };
    let code = driver_opts(Mode::EmitObject, &lib_dir.join("A.cinch"), Some(&obj_out), &opts)
        .expect("per-module object emission for SCC library must succeed");
    assert_eq!(code, 0);
    assert!(
        find_files_with_ext(&lib_dir, "cinchif").is_empty(),
        "loose .cinchif files must never be written"
    );

    // 2. Build & run executable proving mutual recursion links cleanly and returns exit code 0.
    let bin_out = dir.join("build/scc_bin");
    let build_out = cinch_cmd(&dir)
        .args(["build", "Main.cinch", "-o", bin_out.to_str().unwrap()])
        .output()
        .expect("run cinch build");
    assert!(
        build_out.status.success(),
        "cinch build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr)
    );
    let run_out = std::process::Command::new(&bin_out).output().expect("execute linked SCC binary");
    assert_eq!(run_out.status.code(), Some(0));

    // 3. Cross-package cycle (`root_pkg` `X` <-> `vendor/dep_pkg` `Y`) MUST still be rejected.
    let cyc_dir = scratch_dir("cross_pkg_cycle");
    std::fs::create_dir_all(cyc_dir.join("vendor/dep_pkg")).unwrap();
    std::fs::write(
        cyc_dir.join("package.toml"),
        no_prelude_manifest("acme/root-pkg", r#"[{ "path": "X.cinch", "name": "X", "exposed": true }]"#),
    )
    .unwrap();
    std::fs::write(
        cyc_dir.join("vendor/dep_pkg/package.toml"),
        no_prelude_manifest("acme/dep-pkg", r#"[{ "path": "Y.cinch", "name": "Y", "exposed": true }]"#),
    )
    .unwrap();
    std::fs::write(cyc_dir.join("X.cinch"), "import Y\nmain: Int\nmain = 0\n").unwrap();
    std::fs::write(cyc_dir.join("vendor/dep_pkg/Y.cinch"), "import X\nhelper: Int\nhelper = 1\n").unwrap();
    let cyc_res = cinch_cmd(&cyc_dir)
        .args(["check", "X.cinch"])
        .output()
        .expect("run cinch check on cross-package cycle");
    assert!(!cyc_res.status.success(), "cross-package cycle must fail");
    let cyc_err = format!(
        "{}{}",
        String::from_utf8_lossy(&cyc_res.stdout),
        String::from_utf8_lossy(&cyc_res.stderr)
    );
    assert!(cyc_err.contains("cycle"), "expected cycle error, got:\n{cyc_err}");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&cyc_dir);
}

#[test]
fn m1_3b_cinchpk1_v11_no_cinchif_and_cross_package_world_union_artifacts_cli() {
    let dir = scratch_dir("cpk_world");
    std::fs::create_dir_all(dir.join("dep_pkg")).unwrap();
    std::fs::create_dir_all(dir.join("app_pkg")).unwrap();

    // Compile `dep_pkg` (`plugin`) to a closed `.o` + `CINCHPK1` `.cpk` publishing `Step4World` Artifact rule!
    std::fs::write(
        dir.join("dep_pkg/package.toml"),
        r#"schema = 2
name = "acme/dep-world"
version = "0.1.0"
meta_plugins = []

[[modules]]
path = "plugin.cinch"
name = "plugin"
exposed = true
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("dep_pkg/plugin.cinch"),
        "\
meta helper-tag: Int
meta helper-tag = 42

meta rule emit-world-artifact = do
  m <- world/meta/modules
  guard (m.path == module-path \"app\")
  insert (compiler/Artifact { rel_path = \"manifests/world.txt\", content = string-to-bytes \"world-ok\", format = \"text\", span = m.span })

export entry-unused
entry-unused: Int
entry-unused = 0
",
    )
    .unwrap();
    let dep_obj = dir.join("dep_pkg/dep.o");
    let dep_cpk = dir.join("dep_pkg/dep.cpk");
    let out_dep = cinch_cmd(&dir.join("dep_pkg"))
        .args(["emit-object", "plugin.cinch", "-o", dep_obj.to_str().unwrap()])
        .output()
        .expect("emit dep .cpk");
    assert!(
        out_dep.status.success(),
        "dep emit-object failed: {}",
        String::from_utf8_lossy(&out_dep.stderr)
    );
    assert!(dep_cpk.is_file(), "dep.cpk must exist");
    let cpk_bytes = std::fs::read(&dep_cpk).unwrap();
    assert!(cpk_bytes.starts_with(b"CINCHPK1"), "sole format must be CINCHPK1");
    assert!(!cpk_bytes.windows(8).any(|w| w == b"CINCHPK4"));
    assert!(
        find_files_with_ext(&dir, "cinchif").is_empty(),
        "zero .cinchif files may be created"
    );

    // Consumer `app.cinch` has NO local `meta` declarations at all.
    std::fs::write(
        dir.join("app_pkg/app.cinch"),
        "\
main: Int
main = 0
",
    )
    .unwrap();

    // 1. Without `"meta_plugins"` grant, must fail with `E-META-CAPABILITY` naming real table (`compiler/Artifact`, not `""`).
    std::fs::write(
        dir.join("app_pkg/package.toml"),
        r#"schema = 2
name = "acme/app-world"
version = "0.1.0"
prelude = "none"
meta_plugins = []

[[modules]]
path = "app.cinch"
name = "app"
exposed = true
"#,
    )
    .unwrap();
    let denied_app = cinch_cmd(&dir.join("app_pkg"))
        .args([
            "check",
            "app.cinch",
            "--interface-optimisations",
            dep_cpk.to_str().unwrap(),
        ])
        .output()
        .expect("run app check without grant");
    assert!(!denied_app.status.success(), "missing meta_plugins grant must fail");
    let denied_err = String::from_utf8_lossy(&denied_app.stderr);
    assert!(
        denied_err.contains("E-META-CAPABILITY") && denied_err.contains("compiler/Artifact"),
        "expected E-META-CAPABILITY naming compiler/Artifact, got:\n{denied_err}"
    );

    // 2. With `"meta_plugins"` grant, clean consumer `app.cinch` fires `dep.cpk` `Step4World` rule
    //    and writes strictly to `app_pkg/build/artifacts/manifests/world.txt` (NO double prefix).
    std::fs::write(
        dir.join("app_pkg/package.toml"),
        r#"schema = 2
name = "acme/app-world"
version = "0.1.0"
prelude = "none"

[[modules]]
path = "app.cinch"
name = "app"
exposed = true

[[meta_plugins]]
module = "plugin"
allow = ["artifacts", "world"]
"#,
    )
    .unwrap();
    let out_app = cinch_cmd(&dir.join("app_pkg"))
        .args([
            "check",
            "app.cinch",
            "--interface-optimisations",
            dep_cpk.to_str().unwrap(),
        ])
        .output()
        .expect("run app check with dep.cpk");
    assert!(
        out_app.status.success(),
        "app check with dep.cpk failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_app.stdout),
        String::from_utf8_lossy(&out_app.stderr)
    );
    assert!(
        find_files_with_ext(&dir, "cinchif").is_empty(),
        "zero .cinchif files after library consumer check"
    );
    let art_file = dir.join("app_pkg/build/artifacts/manifests/world.txt");
    assert!(art_file.is_file(), "expected artifact at {}", art_file.display());
    assert!(
        !dir.join("app_pkg/build/artifacts/build/artifacts").exists(),
        "double build/artifacts prefix must never exist"
    );
    assert_eq!(std::fs::read_to_string(&art_file).unwrap(), "world-ok");

    // 3. Symlink escape inside `build/artifacts/` MUST be rejected (Spec §7.3).
    #[cfg(unix)]
    {
        let sym_dir = dir.join("sym_pkg");
        let outside_dir = dir.join("outside");
        std::fs::create_dir_all(sym_dir.join("build/artifacts/symdir")).unwrap();
        std::fs::create_dir_all(&outside_dir).unwrap();
        std::os::unix::fs::symlink(&outside_dir, sym_dir.join("build/artifacts/symdir/escape")).unwrap();
        std::fs::write(
            sym_dir.join("package.toml"),
            base_manifest(
                "acme/sym-test",
                r#"[{ "path": "main.cinch", "name": "main", "exposed": true }]"#,
            ),
        )
        .unwrap();
        std::fs::write(
            sym_dir.join("main.cinch"),
            "\
meta rule try-symlink = do
  m <- meta/modules
  insert (compiler/Artifact { rel_path = \"symdir/escape/pwned.txt\", content = string-to-bytes \"PWNED\", format = \"text\", span = m.span })
main: Int
main = 0
",
        )
        .unwrap();
        let sym_out = cinch_cmd(&sym_dir)
            .args(["check", "main.cinch"])
            .output()
            .expect("run symlink escape check");
        assert!(!sym_out.status.success(), "symlink escape must fail");
        let sym_err = String::from_utf8_lossy(&sym_out.stderr);
        assert!(
            sym_err.contains("E-META-ARTIFACT-PATH"),
            "expected E-META-ARTIFACT-PATH, got:\n{sym_err}"
        );
        assert!(
            !outside_dir.join("pwned.txt").exists(),
            "symlink escape must not write outside build/artifacts/"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3b_sarif_codeflows_fixes_and_cinch_meta_graph_diff_cli() {
    let dir = scratch_dir("sarif_cli");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest("acme/sarif-demo", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    )
    .unwrap();
    let src_v1 = "\
helper: Int -> Int
helper x = x

keep-call: Int -> Int
keep-call n = helper n

meta lint flag-helper = do
  f <- meta/functions { name = \"helper\" }
  c <- meta/calls
  guard (c.callee == f.symbol)
  warn-at c \"W-DEMO-CALL\" \"avoid helper\"

main: Int
main = keep-call 1
";
    std::fs::write(dir.join("Main.cinch"), src_v1).unwrap();

    // 1. Verify `--format sarif` emits valid SARIF 2.1.0 JSON via CLI
    let sarif_out = cinch_cmd(&dir)
        .args(["check", "Main.cinch", "--format", "sarif"])
        .output()
        .expect("run cinch check --format sarif");
    assert!(
        sarif_out.status.success(),
        "sarif check failed: {}",
        String::from_utf8_lossy(&sarif_out.stderr)
    );
    let sarif_json: serde_json::Value =
        serde_json::from_slice(&sarif_out.stdout).expect("stdout must be valid SARIF JSON");
    assert_eq!(sarif_json["version"], "2.1.0");
    let results = sarif_json["runs"][0]["results"]
        .as_array()
        .expect("runs[0].results array");
    assert!(
        results.iter().any(|r| r["ruleId"] == "W-DEMO-CALL"),
        "expected W-DEMO-CALL in SARIF results: {sarif_json}"
    );

    // 2. Verify `render_sarif_report` emits `codeFlows` and `fixes` when present
    let rec = cinch::meta_driver::MetaDiagnosticRecord {
        severity: "Warning".into(),
        code: "W-FLOW-FIX".into(),
        module: "Main".into(),
        span: cinch::ast::Span::new(10, 8),
        message: "suggest fix".into(),
        notes: vec![],
        target: Some("Main/main".into()),
        derivation: None,
        code_flow: vec![
            (cinch::ast::Span::new(2, 1), "entry".into()),
            (cinch::ast::Span::new(10, 8), "sink".into()),
        ],
        suggest_edit: Some(cinch::meta_driver::SuggestEdit {
            module: Some("Main".into()),
            span: cinch::ast::Span::new(10, 8),
            replacement: "direct 1".into(),
            description: "inline call".into(),
            verified: Some(true),
        }),
    };
    let mut mod_files = std::collections::HashMap::new();
    mod_files.insert("Main".into(), "Main.cinch".into());
    let rendered = cinch::sarif::render_sarif_report(&[rec], &mod_files);
    let parsed_sarif: serde_json::Value = serde_json::from_str(&rendered).unwrap();
    assert_eq!(parsed_sarif["version"], "2.1.0");
    assert!(parsed_sarif["runs"][0]["results"][0]["codeFlows"].is_array());
    assert!(parsed_sarif["runs"][0]["results"][0]["fixes"].is_array());

    // 3. Verify `cinch meta graph` and `cinch meta graph --dot`
    let g_txt = cinch_cmd(&dir)
        .args(["meta", "graph", "Main.cinch"])
        .output()
        .expect("cinch meta graph");
    assert!(g_txt.status.success());
    let g_txt_s = String::from_utf8_lossy(&g_txt.stdout);
    assert!(g_txt_s.contains("Module SCCs") && g_txt_s.contains("Main"), "{g_txt_s}");

    let g_dot = cinch_cmd(&dir)
        .args(["meta", "graph", "--dot", "Main.cinch"])
        .output()
        .expect("cinch meta graph --dot");
    assert!(g_dot.status.success());
    assert!(String::from_utf8_lossy(&g_dot.stdout).contains("digraph MetaGraph"));

    let g_json = cinch_cmd(&dir)
        .args(["meta", "graph", "--json", "Main.cinch"])
        .output()
        .expect("cinch meta graph --json");
    assert!(g_json.status.success());
    let g_json_v: serde_json::Value = serde_json::from_slice(&g_json.stdout).expect("valid meta graph JSON");
    assert!(g_json_v["sccs"].is_array() && g_json_v["tables"].is_object());

    let g_strata = cinch_cmd(&dir)
        .args(["meta", "graph", "--strata", "Main.cinch"])
        .output()
        .expect("cinch meta graph --strata");
    assert!(g_strata.status.success());
    assert!(String::from_utf8_lossy(&g_strata.stdout).contains("Meta Strata"));

    let g_bad = cinch_cmd(&dir)
        .args(["meta", "graph", "--mermaid", "Main.cinch"])
        .output()
        .expect("cinch meta graph --mermaid");
    assert!(!g_bad.status.success(), "unknown flag --mermaid must be rejected");

    // 3b. Verify `--format sarif` on `Error` diagnostic STILL emits valid SARIF 2.1.0 JSON
    //     (including `codeFlows` from `diag/path` and `fixes` from `diag/fix`) with non-zero exit.
    std::fs::write(
        dir.join("Main.cinch"),
        "\
import meta/compiler (diag)

helper: Int -> Int
helper x = x

keep-call: Int -> Int
keep-call n = helper n

meta lint err-helper = do
  f <- meta/functions { name = \"helper\" }
  c <- meta/calls
  guard (c.callee == f.symbol)
  insert compiler/Diagnostic (
    diag/error \"E-FLOW-ERR\" c.span \"forbidden helper\"
      |> diag/path [(f.span, \"defined here\"), (c.span, \"called here\")]
      |> diag/fix c.span \"n\" \"inline helper\"
  )

main: Int
main = keep-call 1
",
    )
    .unwrap();
    let sarif_err_out = cinch_cmd(&dir)
        .args(["check", "Main.cinch", "--format", "sarif"])
        .output()
        .expect("run cinch check --format sarif on error");
    assert!(!sarif_err_out.status.success(), "Error diagnostic must exit non-zero");
    let sarif_err_json: serde_json::Value = serde_json::from_slice(&sarif_err_out.stdout)
        .unwrap_or_else(|e| {
            panic!(
                "stdout must contain valid SARIF JSON even on Error ({e}):\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&sarif_err_out.stdout),
                String::from_utf8_lossy(&sarif_err_out.stderr)
            )
        });
    assert_eq!(sarif_err_json["version"], "2.1.0");
    let err_res = &sarif_err_json["runs"][0]["results"][0];
    assert_eq!(
        err_res["ruleId"],
        "E-FLOW-ERR",
        "unexpected SARIF error result:\nstderr: {}\nsarif: {sarif_err_json}",
        String::from_utf8_lossy(&sarif_err_out.stderr)
    );
    assert_eq!(err_res["level"], "error");
    assert_eq!(
        err_res["codeFlows"][0]["threadFlows"][0]["locations"].as_array().map(|a| a.len()),
        Some(2)
    );
    assert_eq!(
        err_res["fixes"][0]["artifactChanges"][0]["replacements"][0]["insertedContent"]["text"],
        "n"
    );

    // 4. Verify `cinch meta diff <old.cpk> <new.cpk>` (library module without `main`)
    std::fs::write(
        dir.join("package.toml"),
        no_prelude_manifest("acme/sarif-demo", r#"[{ "path": "Lib.cinch", "name": "Lib", "exposed": true }]"#),
    )
    .unwrap();
    std::fs::write(
        dir.join("Lib.cinch"),
        "\
export helper
helper: Int -> Int
helper x = x
",
    )
    .unwrap();
    let o1 = dir.join("v1.o");
    let cpk1 = dir.join("v1.cpk");
    assert!(cinch_cmd(&dir)
        .args(["emit-object", "Lib.cinch", "-o", o1.to_str().unwrap()])
        .status()
        .unwrap()
        .success());
    std::fs::write(
        dir.join("Lib.cinch"),
        "\
export helper, extra-pub
helper: Int -> Int
helper x = x
extra-pub: Int -> Int
extra-pub y = y
",
    )
    .unwrap();
    let o2 = dir.join("v2.o");
    let cpk2 = dir.join("v2.cpk");
    assert!(cinch_cmd(&dir)
        .args(["emit-object", "Lib.cinch", "-o", o2.to_str().unwrap()])
        .status()
        .unwrap()
        .success());
    let diff_out = cinch_cmd(&dir)
        .args(["meta", "diff", cpk1.to_str().unwrap(), cpk2.to_str().unwrap()])
        .output()
        .expect("cinch meta diff");
    assert!(
        diff_out.status.success(),
        "meta diff failed: {}",
        String::from_utf8_lossy(&diff_out.stderr)
    );
    let diff_s = String::from_utf8_lossy(&diff_out.stdout);
    assert!(diff_s.contains("module Lib:"), "expected diff on Lib, got: {diff_s}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3b_incremental_session_cinchpk1_no_cinchif_and_salsa_query_memory() {
    let dir = scratch_dir("incr_no_prelude");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest("acme/incr-demo", r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
meta table Tag = { sym: Symbol, score: Nat }
fact Tag { sym = 'Main/helper, score = 7 }

meta rule emit-gen = do
  t <- meta/modules
  guard (t.path == module-path \"Main\")
  insert (compiler/ValueDecl { module = module-path \"Main\", decl = quote-decls { gen-id: Int -> Int; gen-id x = x }, origin = t.span })

helper: Int -> Int
helper x = x
main: Int
main = helper 0
",
    )
    .unwrap();

    let (mut session, cold) = Session::open(&dir.join("Main.cinch")).expect("Session::open");
    assert!(cold.chain_ok && cold.link.verified, "{cold:?}");
    assert!(dir.join("build/Main.cpk").is_file(), "Main.cpk must be written");
    assert!(
        find_files_with_ext(&dir, "cinchif").is_empty(),
        "incremental session must emit zero .cinchif files"
    );

    // Exercise live `Session` queries: `Signature`, `GeneratedDecls`, `MetaStratum`, `MetaTable`, `CoreAnalysisFacts`.
    let sig = session
        .query(Query::Signature("v:Main.helper".into()))
        .expect("signature query");
    assert!(sig.contains("Int"), "{sig}");
    let gen_q = session
        .query(Query::GeneratedDecls("Main".into()))
        .expect("generated decls query");
    assert!(gen_q.contains("gen-id"), "expected gen-id in GeneratedDecls, got: {gen_q}");
    let stratum_q = session
        .query(Query::MetaStratum(MetaScope::Package, 0))
        .expect("meta stratum query");
    assert!(stratum_q.contains("tables="), "expected MetaStratum digest, got: {stratum_q}");
    let calls_tid = cinch::meta_tables::TableRegistry::with_builtins()
        .id_of("meta/calls")
        .expect("meta/calls tid");
    let calls_q = session
        .query(Query::MetaTable(MetaScope::Package, calls_tid))
        .expect("meta/calls table query");
    assert!(!calls_q.is_empty(), "expected MetaTable fingerprint");
    let core_q = session
        .query(Query::CoreAnalysisFacts("Main.main".into(), cinch::driver::query::CoreFactKind::Usage))
        .expect("core analysis facts query");
    assert!(!core_q.is_empty(), "expected CoreAnalysisFacts digest");

    // Warm rebuild produces zero rechecked modules.
    let warm = session.rebuild_edits().expect("warm rebuild");
    assert!(warm.rechecked.is_empty() && warm.chain_ok, "{warm:?}");

    // Direct `Engine` check: `MetaTable` / `MetaTableBucket` stays 0B (not memoized) when unread,
    // and durability tiers track `High` vs `Low` revisions independently.
    let mut engine: Engine<Value> = Engine::new();
    let tid = TableId(7);
    let unread_q = Query::MetaTable(MetaScope::Local, tid);
    assert!(!engine.is_memoized(&unread_q));
    engine.set_input_with_durability("source:prelude", Value::Text("p1".into()), Durability::High);
    let high_rev = engine.last_changed_at(Durability::High);
    engine.set_input_with_durability("source:Main", Value::Text("m1".into()), Durability::Low);
    assert_eq!(engine.last_changed_at(Durability::High), high_rev);

    // Check `Iface` SCC ref default invariants
    let iface = Iface::new("Main", "h");
    assert_eq!(iface.schema, SCHEMA_VERSION);
    let iref = IfaceRef {
        module: "Sub".into(),
        in_scc: false,
        iface_hash: "h2".into(),
    };
    assert!(!iref.in_scc);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m1_3b_hidesymbol_spread_by_rule_and_param_needs_unconstrained_source_instance_cli() {
    // 1. A `HideSymbol` row hides exactly its symbol: `app -> dep.wrapper-fn -> dep.secret-fn`
    //    passes with only `dep/secret-fn` hidden, and a rule that spreads the row up
    //    `world/meta/calls` (dep's `.cpk` `call_summary`) hides `dep/wrapper-fn` by name.
    let hide_rule = |spread: bool| {
        let spread_rule = if spread {
            "meta rule hide-callers = do
  m <- meta/modules
  guard (m.path == module-path \"app\")
  c <- world/meta/calls { callee = 'dep/secret-fn }
  insert (compiler/HideSymbol { in_module = module-path \"app\", symbol = c.caller, reason = \"calls the secret\", span = m.span })
"
        } else {
            ""
        };
        format!(
            "\
import dep
meta rule hide-secret = do
  m <- meta/modules
  guard (m.path == module-path \"app\")
  insert (compiler/HideSymbol {{ in_module = module-path \"app\", symbol = 'dep/secret-fn, reason = \"forbidden secret\", span = m.span }})
{spread_rule}main: Int
main = wrapper-fn 1
"
        )
    };
    for spread in [false, true] {
        let dir = scratch_dir("hide_transitive");
        std::fs::create_dir_all(dir.join("vendor/dep")).unwrap();
        std::fs::write(
            dir.join("package.toml"),
            base_manifest(
                "acme/app-hide",
                r#"[{ "path": "app.cinch", "name": "app", "exposed": true }]"#,
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("vendor/dep/package.toml"),
            no_prelude_manifest(
                "acme/dep-hide",
                r#"[{ "path": "dep.cinch", "name": "dep", "exposed": true }]"#,
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("vendor/dep/dep.cinch"),
            "\
export secret-fn, wrapper-fn
secret-fn: Int -> Int
secret-fn x = x
wrapper-fn: Int -> Int
wrapper-fn x = secret-fn x
",
        )
        .unwrap();
        std::fs::write(dir.join("app.cinch"), hide_rule(spread)).unwrap();
        let hide_out = cinch_cmd(&dir)
            .args(["check", "app.cinch"])
            .output()
            .expect("run HideSymbol check");
        let hide_err = String::from_utf8_lossy(&hide_out.stderr);
        if spread {
            assert!(
                !hide_out.status.success()
                    && hide_err.contains("E-META-HIDDEN-SYMBOL")
                    && hide_err.contains("dep/wrapper-fn")
                    && hide_err.contains("calls the secret"),
                "expected E-META-HIDDEN-SYMBOL for dep/wrapper-fn, got:\n{hide_err}"
            );
        } else {
            assert!(hide_out.status.success(), "a caller of a hidden symbol is not itself hidden:\n{hide_err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // 2. `ParamNeeds` with unconstrained `instance EqSig (Ptr a)` must yield `needed = false` for `Box a = MkBox (Ptr a)`,
    //    while `Rose a = Node a (List (Rose a))` still yields `needed = true`!
    let pn_dir = scratch_dir("param_needs_ptr");
    std::fs::write(
        pn_dir.join("package.toml"),
        no_prelude_manifest(
            "acme/pn-ptr",
            r#"[
              { "path": "eqsig.cinch", "name": "eqsig", "exposed": true },
              { "path": "app.cinch", "name": "app", "exposed": true }
            ]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        pn_dir.join("eqsig.cinch"),
        "\
import app
import data/bool (not)
import meta/compiler (diag, decl)
import text/show (show)
export EqSig, eq-sig, List, Nil, Cons
data List a | Nil | Cons a (List a)
signature EqSig a
  eq-sig: a -> a -> Bool

meta inst-box: InstanceDeclAst
meta inst-box = quote-instance
  instance EqSig (Box Int)
    eq-sig _ _ = True

meta inst-rose: InstanceDeclAst
meta inst-rose = quote-instance
  instance EqSig (Rose Int)
    eq-sig _ _ = True

meta rule report-param-needs = do
  pn <- meta/ParamNeeds
  guard (pn.needed)
  t <- meta/types { symbol = pn.type_name }
  insert compiler/Diagnostic (diag/warning \"W-PN-TRUE\" t.span (show pn.type_name))

meta rule report-param-false = do
  pn <- meta/ParamNeeds
  guard (not pn.needed)
  t <- meta/types { symbol = pn.type_name }
  insert compiler/Diagnostic (diag/warning \"W-PN-FALSE\" t.span (show pn.type_name))

meta rule derive-box = do
  req <- compiler/DeriveRequest
  t <- meta/types { name = \"Box\" }
  guard (req.target == t.symbol)
  insert compiler/InstanceDecl (decl/in req.target_module req.span inst-box)

meta rule derive-rose = do
  req <- compiler/DeriveRequest
  t <- meta/types { name = \"Rose\" }
  guard (req.target == t.symbol)
  insert compiler/InstanceDecl (decl/in req.target_module req.span inst-rose)
",
    )
    .unwrap();
    std::fs::write(
        pn_dir.join("app.cinch"),
        "\
import eqsig
export Box, MkBox, Rose, Node
data Ptr a | MkPtr a
instance EqSig (Ptr a)
  eq-sig _ _ = True
data Box a deriving (EqSig) | MkBox (Ptr a)
data Rose a deriving (EqSig) | Node a (List (Rose a))
main: Int
main = 0
",
    )
    .unwrap();
    let pn_out = cinch_cmd(&pn_dir)
        .args(["check", "app.cinch"])
        .output()
        .expect("run ParamNeeds Ptr check");
    assert!(
        pn_out.status.success(),
        "ParamNeeds Ptr check failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&pn_out.stdout),
        String::from_utf8_lossy(&pn_out.stderr)
    );
    let pn_stderr = String::from_utf8_lossy(&pn_out.stderr);
    assert!(
        pn_stderr.contains("W-PN-FALSE") && pn_stderr.contains("app/Box"),
        "expected W-PN-FALSE for app/Box (unconstrained Ptr a), got:\n{pn_stderr}"
    );
    assert!(
        pn_stderr.contains("W-PN-TRUE") && pn_stderr.contains("app/Rose"),
        "expected W-PN-TRUE for app/Rose, got:\n{pn_stderr}"
    );
    assert!(
        !pn_stderr.lines().any(|l| l.contains("W-PN-TRUE") && l.contains("app/Box")),
        "app/Box must NOT emit W-PN-TRUE:\n{pn_stderr}"
    );
    let _ = std::fs::remove_dir_all(&pn_dir);
}

#[test]
fn m1_3b_multi_insert_meta_lint_and_rule_before_antijoin_hashjoin_cli() {
    // (a) `meta lint` with `error-at` followed by `warn-at` (both plain `cinch check` and `--format sarif`),
    //     plus `insert compiler/Diagnostic (diag/error ... |> diag/path ... |> diag/fix ...)` followed by `diag/warn`.
    let dir = scratch_dir("multi_diag_lint");
    std::fs::write(
        dir.join("package.toml"),
        base_manifest(
            "acme/multi-diag",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("Main.cinch"),
        "\
import meta/compiler (diag)

helper: Int -> Int
helper x = x

keep-call: Int -> Int
keep-call n = helper n

meta lint two-diags = do
  f <- meta/functions { name = \"helper\" }
  c <- meta/calls
  guard (c.callee == f.symbol)
  error-at c \"E-FIRST\" \"must fail\"
  warn-at f \"W-SECOND\" \"just a warning\"

main: Int
main = keep-call 1
",
    )
    .unwrap();

    let plain = cinch_cmd(&dir)
        .args(["check", "Main.cinch"])
        .output()
        .expect("run plain cinch check on two-diags");
    assert!(
        !plain.status.success(),
        "plain cinch check with E-FIRST + W-SECOND must exit non-zero"
    );
    let plain_err = String::from_utf8_lossy(&plain.stderr);
    assert!(
        plain_err.contains("E-FIRST") && plain_err.contains("must fail"),
        "plain stderr must contain E-FIRST, got:\n{plain_err}"
    );
    assert!(
        plain_err.contains("W-SECOND") && plain_err.contains("just a warning"),
        "plain stderr must contain W-SECOND, got:\n{plain_err}"
    );

    let sarif = cinch_cmd(&dir)
        .args(["check", "Main.cinch", "--format", "sarif"])
        .output()
        .expect("run sarif cinch check on two-diags");
    assert!(
        !sarif.status.success(),
        "sarif cinch check with E-FIRST + W-SECOND must exit non-zero"
    );
    let sarif_json: serde_json::Value = serde_json::from_slice(&sarif.stdout)
        .unwrap_or_else(|e| {
            panic!(
                "invalid SARIF JSON ({e}):\nstdout: {}\nstderr: {}",
                String::from_utf8_lossy(&sarif.stdout),
                String::from_utf8_lossy(&sarif.stderr)
            )
        });
    assert_eq!(sarif_json["version"], "2.1.0");
    let results = sarif_json["runs"][0]["results"]
        .as_array()
        .expect("SARIF runs[0].results");
    assert!(
        results.iter().any(|r| r["ruleId"] == "E-FIRST" && r["level"] == "error"),
        "SARIF must contain E-FIRST (error): {sarif_json}"
    );
    assert!(
        results.iter().any(|r| r["ruleId"] == "W-SECOND" && r["level"] == "warning"),
        "SARIF must contain W-SECOND (warning): {sarif_json}"
    );

    // Also test two `insert compiler/Diagnostic` statements with `diag/path` + `diag/fix` then `diag/warn`
    std::fs::write(
        dir.join("Main.cinch"),
        "\
import meta/compiler (diag)

helper: Int -> Int
helper x = x

keep-call: Int -> Int
keep-call n = helper n

meta lint two-flow-diags = do
  f <- meta/functions { name = \"helper\" }
  c <- meta/calls
  guard (c.callee == f.symbol)
  insert compiler/Diagnostic (
    diag/error \"E-FLOW-ERR\" c.span \"forbidden helper\"
      |> diag/path [(f.span, \"defined here\"), (c.span, \"called here\")]
      |> diag/fix c.span \"n\" \"inline helper\"
  )
  insert compiler/Diagnostic (diag/warn \"W-FLOW-WARN\" f.span \"warn helper\")

main: Int
main = keep-call 1
",
    )
    .unwrap();
    let sarif2 = cinch_cmd(&dir)
        .args(["check", "Main.cinch", "--format", "sarif"])
        .output()
        .expect("run sarif cinch check on two-flow-diags");
    assert!(!sarif2.status.success(), "E-FLOW-ERR + W-FLOW-WARN must exit non-zero");
    let sarif2_json: serde_json::Value = serde_json::from_slice(&sarif2.stdout)
        .expect("valid SARIF JSON for two-flow-diags");
    let results2 = sarif2_json["runs"][0]["results"]
        .as_array()
        .expect("SARIF runs[0].results");
    let err_flow = results2
        .iter()
        .find(|r| r["ruleId"] == "E-FLOW-ERR")
        .unwrap_or_else(|| panic!("missing E-FLOW-ERR in SARIF: {sarif2_json}"));
    assert_eq!(err_flow["level"], "error");
    assert_eq!(
        err_flow["codeFlows"][0]["threadFlows"][0]["locations"].as_array().map(|a| a.len()),
        Some(2)
    );
    assert_eq!(
        err_flow["fixes"][0]["artifactChanges"][0]["replacements"][0]["insertedContent"]["text"],
        "n"
    );
    assert!(
        results2.iter().any(|r| r["ruleId"] == "W-FLOW-WARN" && r["level"] == "warning"),
        "missing W-FLOW-WARN in SARIF: {sarif2_json}"
    );
    let _ = std::fs::remove_dir_all(&dir);

    // (b) `meta rule` with `insert (compiler/Artifact ...)` before `guard (none? ...)` and before a keyed scan (`HashJoin`)
    let rdir = scratch_dir("rule_before_none_hashjoin");
    std::fs::write(
        rdir.join("package.toml"),
        base_manifest(
            "acme/rule-sink",
            r#"[{ "path": "Main.cinch", "name": "Main", "exposed": true }]"#,
        ),
    )
    .unwrap();
    std::fs::write(
        rdir.join("Main.cinch"),
        "\
meta table Block = { label: String }
meta table Side = { tag: String, key: Int }
meta table Hop = { src: Int, dst: Int }
fact Hop { src = 1, dst = 2 }
fact Hop { src = 2, dst = 3 }

helper: Int -> Int
helper x = x

keep-call: Int -> Int
keep-call n = helper n

meta rule insert-then-none = do
  m <- meta/modules
  insert (compiler/Artifact { rel_path = \"before_none.txt\", content = string-to-bytes \"ok-before-none\", format = \"text\", span = m.span })
  guard (none? (do b <- Block; pure b))
  insert (compiler/Artifact { rel_path = \"after_none.txt\", content = string-to-bytes \"ok-after-none\", format = \"text\", span = m.span })

meta rule insert-then-hashjoin = do
  f <- meta/functions { name = \"helper\" }
  insert (compiler/Artifact { rel_path = \"before_hj.txt\", content = string-to-bytes \"ok-before-hj\", format = \"text\", span = f.span })
  c <- meta/calls { callee = f.symbol }
  insert (compiler/Artifact { rel_path = \"after_hj.txt\", content = string-to-bytes \"ok-after-hj\", format = \"text\", span = c.span })

meta rule self-join-with-side-insert = do
  h1 <- Hop
  insert (Side { tag = \"visited\", key = h1.src })
  h2 <- Hop { src = h1.dst }
  insert (Hop { src = h1.src, dst = h2.dst })

meta lint check-side = do
  s <- Side { key = 1 }
  h <- Hop { src = 1, dst = 3 }
  warn-at (1, 1) \"W-SIDE-AND-HOP\" \"both side and transitive hop present\"

main: Int
main = keep-call 1
",
    )
    .unwrap();

    let rout = cinch_cmd(&rdir)
        .args(["check", "Main.cinch"])
        .output()
        .expect("run cinch check for insert-then-none and insert-then-hashjoin");
    assert!(
        rout.status.success(),
        "cinch check failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&rout.stdout),
        String::from_utf8_lossy(&rout.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(rdir.join("build/artifacts/before_none.txt")).unwrap(),
        "ok-before-none"
    );
    assert_eq!(
        std::fs::read_to_string(rdir.join("build/artifacts/after_none.txt")).unwrap(),
        "ok-after-none"
    );
    assert_eq!(
        std::fs::read_to_string(rdir.join("build/artifacts/before_hj.txt")).unwrap(),
        "ok-before-hj"
    );
    assert_eq!(
        std::fs::read_to_string(rdir.join("build/artifacts/after_hj.txt")).unwrap(),
        "ok-after-hj"
    );
    let rerr = String::from_utf8_lossy(&rout.stderr);
    assert!(
        rerr.contains("W-SIDE-AND-HOP"),
        "expected W-SIDE-AND-HOP proving both Side insert before self-join HashJoin and Hop transitive join succeeded:\n{rerr}"
    );
    let _ = std::fs::remove_dir_all(&rdir);
}
