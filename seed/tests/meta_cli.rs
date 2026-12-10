//! Integration tests for the `cinch meta schema|query|inspect|explain|stats`
//! inspection commands (relational metaprogramming proposal section 13.1).
//!
//! Every case runs the built CLI against `tests/fixtures/meta-cli/routes.cinch`
//! and asserts on concrete output, including the error paths.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;

/// A minimal base package: these fixtures declare `prelude: "none"`, so the
/// only thing the base has to supply is a parseable facade.
static BASE_DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    let dir = std::env::temp_dir().join(format!("cinch_meta_cli_base_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create base dir");
    std::fs::write(
        dir.join("cinch-base.cinchpkg"),
        r#"{
  "schema": 1,
  "name": "cinch-base",
  "version": "0.1.0",
  "modules": [ { "name": "prelude", "path": "prelude.cinch", "facade": true, "embedded": true } ]
}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join(".cinchpkg"),
        r#"{
  "schema": 2,
  "name": "cinch/stdlib",
  "version": "0.1.0",
  "modules": [ { "name": "prelude", "path": "prelude.cinch", "exposed": true } ]
}"#,
    )
    .unwrap();
    std::fs::write(dir.join("prelude.cinch"), "export id-base\nid-base: a -> a\nid-base x = x\n")
        .unwrap();
    unsafe {
        std::env::set_var("CINCH_BASE", &dir);
        std::env::set_var("CINCH_STDLIB", &dir);
    }
    dir
});

fn base_dir() -> &'static Path {
    BASE_DIR.as_path()
}

/// The fixture project, copied to a scratch directory so `cinch check`'s
/// `build/` output never lands in the source tree.
fn fixture_project() -> PathBuf {
    project_with("routes.cinch")
}

/// A scratch project whose single module is the named fixture file.
fn project_with(module_file: &str) -> PathBuf {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let _ = base_dir();
    let n = CTR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_meta_cli_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/meta-cli");
    std::fs::copy(src.join(module_file), dir.join(module_file)).expect("copy fixture");
    std::fs::write(
        dir.join(".cinchpkg"),
        format!(
            r#"{{
  "schema": 2,
  "name": "acme/meta-cli-fixture",
  "version": "0.1.0",
  "prelude": "none",
  "modules": [ {{ "path": "{module_file}", "name": "Main", "exposed": true }} ]
}}"#
        ),
    )
    .unwrap();
    dir
}

/// Run `cinch meta <args>` in `dir`, returning `(status code, stdout, stderr)`.
fn meta(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cinch"))
        .current_dir(dir)
        .env("CINCH_BASE", base_dir())
        .env("CINCH_STDLIB", base_dir())
        .arg("meta")
        .args(args)
        .output()
        .expect("run cinch meta");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let (code, stdout, stderr) = meta(dir, args);
    assert_eq!(code, 0, "cinch meta {args:?} failed: {stderr}");
    stdout
}

#[test]
fn meta_schema_lists_user_table_fields_and_key() {
    let dir = fixture_project();
    let text = ok(&dir, &["schema", "routes.cinch"]);
    // The keyed table names every field, its types, and the `#[key(...)]` columns.
    let route: Vec<&str> = text
        .lines()
        .skip_while(|l| !l.starts_with("user/Main/Route "))
        .take(4)
        .collect();
    assert_eq!(route.len(), 4, "expected a header and three fields:\n{text}");
    assert!(route[0].contains("(Table, user-defined"), "{:?}", route[0]);
    assert!(route[1].contains("method [key]: String"), "{:?}", route[1]);
    assert!(route[2].contains("path [key]: String"), "{:?}", route[2]);
    assert!(route[3].contains("handler: Symbol"), "{:?}", route[3]);
    // A lattice reports its join, and a constrained table reports the check.
    assert!(text.contains("join: Max Nat"), "lattice join missing:\n{text}");
    assert!(
        text.contains("check (handler != \"\"): handler must not be empty"),
        "check constraint missing:\n{text}"
    );

    // `--json` is the same information, machine readable.
    let json = ok(&dir, &["schema", "--json", "routes.cinch"]);
    let doc: serde_json::Value = serde_json::from_str(&json).expect("schema json");
    let route = doc["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "user/Main/Route")
        .expect("user/Main/Route in json schema");
    assert_eq!(route["key_columns"], serde_json::json!(["method", "path"]));
    assert_eq!(route["columns"][2]["name"], "handler");
    assert_eq!(route["columns"][2]["type"], "Symbol");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_query_returns_rows_in_every_format() {
    let dir = fixture_project();
    let query = "do { r <- Route; yield (r.method, r.path) }";

    let table = ok(&dir, &["query", query, "routes.cinch"]);
    assert!(table.contains("method"), "{table}");
    assert!(table.contains("path"), "{table}");
    for expected in ["GET", "/users", "POST", "/health", "DELETE"] {
        assert!(table.contains(expected), "missing {expected} in:\n{table}");
    }

    let json = ok(&dir, &["query", query, "--format", "json", "routes.cinch"]);
    let rows: serde_json::Value = serde_json::from_str(&json).expect("query json");
    let rows = rows.as_array().expect("array of rows");
    assert_eq!(rows.len(), 4, "{json}");
    assert!(rows.iter().any(|r| r["method"] == "GET" && r["path"] == "/users"));

    let csv = ok(&dir, &["query", query, "--format", "csv", "routes.cinch"]);
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("method,path"));
    assert!(csv.contains("GET,/users"), "{csv}");
    assert_eq!(csv.lines().count(), 5, "{csv}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_query_reads_converged_recursive_rows_and_rejects_writes() {
    let dir = fixture_project();
    let text = ok(
        &dir,
        &[
            "query",
            "do { r <- Reach; guard (r.src == 1); yield (r.src, r.dst) }",
            "--format",
            "csv",
            "routes.cinch",
        ],
    );
    assert_eq!(text.lines().next(), Some("src,dst"), "{text}");
    assert!(text.contains("1,2") && text.contains("1,3") && text.contains("1,4"), "{text}");

    // A query that inserts is refused rather than silently mutating anything.
    let (code, _, stderr) = meta(
        &dir,
        &[
            "query",
            "do { r <- Route; insert (Route { method = r.method, path = r.path, handler = r.handler }) }",
            "routes.cinch",
        ],
    );
    assert_eq!(code, 1);
    assert!(stderr.contains("read-only"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_inspect_prints_canonical_order_and_honors_filter() {
    let dir = fixture_project();

    // Canonical order is the row's own column order, not insertion order.
    let reach = ok(&dir, &["inspect", "user/Main/Reach", "routes.cinch"]);
    assert!(reach.contains("(6 rows)"), "{reach}");
    let pairs: Vec<&str> = reach
        .lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
        .map(|l| l.split_whitespace().next().unwrap_or(""))
        .collect();
    let mut sorted = pairs.clone();
    sorted.sort_unstable();
    assert_eq!(pairs, sorted, "rows are not in canonical order:\n{reach}");

    let filtered = ok(&dir, &["inspect", "Route", "--filter", "method=GET", "routes.cinch"]);
    assert!(filtered.contains("(2 rows)"), "{filtered}");
    assert!(!filtered.contains("POST"), "{filtered}");
    assert!(filtered.contains("/users") && filtered.contains("/health"), "{filtered}");

    // A lattice prints its joined value, which for `Max Nat` is the maximum.
    let hits = ok(&dir, &["inspect", "Hits", "routes.cinch"]);
    assert!(hits.contains("\"/users\""), "{hits}");
    assert!(hits.contains("9"), "the joined maximum is missing:\n{hits}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_explain_prints_a_derivation_tree_naming_rule_and_premises() {
    let dir = fixture_project();

    // One hop: the base rule over the edge table.
    let base = ok(&dir, &["explain", "Reach", "1,2", "routes.cinch"]);
    assert!(base.contains("user/Main/Reach 1, 2"), "{base}");
    assert!(base.contains("<- rule reach-base"), "{base}");
    assert!(base.contains("user/Main/Hop"), "{base}");
    // The base rule's own premise is a `fact`, so it prints no deeper level.
    assert_eq!(base.matches("<- rule").count(), 1, "{base}");

    // Three hops: the recursive rule must chain back through the two-hop row,
    // and each level must name the premise it actually used.
    let deep = ok(&dir, &["explain", "Reach", "1,4", "routes.cinch"]);
    assert!(deep.contains("<- rule reach-step"), "{deep}");
    assert!(deep.contains("user/Main/Reach"), "the recursive premise is missing:\n{deep}");
    assert!(deep.contains("user/Main/Hop"), "{deep}");
    assert!(deep.contains("reach-base"), "the chain does not reach a base fact:\n{deep}");
    let depth = deep.matches("<- rule").count();
    assert_eq!(depth, 3, "expected a three-level proof tree:\n{deep}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_stats_reports_per_stratum_counts_and_join_order() {
    let dir = fixture_project();
    let text = ok(&dir, &["stats", "routes.cinch"]);
    assert!(text.contains("Strata ("), "{text}");
    // The recursive reachability stratum reports its rules, iterations and rows.
    let reach = text
        .lines()
        .find(|l| l.contains("tables=user/Main/Reach"))
        .unwrap_or_else(|| panic!("no reachability stratum:\n{text}"));
    assert!(reach.contains("[recursive]"), "{reach}");
    assert!(reach.contains("rules=2"), "{reach}");
    assert!(reach.contains("iters=4"), "{reach}");
    assert!(text.contains("Main.reach-base: iters="), "{text}");
    assert!(text.contains("Main.reach-step: iters="), "{text}");
    assert!(text.contains("user/Main/Hop=3"), "row counts missing:\n{text}");

    // `--explain-plan` prints the access path and join order for one rule.
    let plan = ok(&dir, &["stats", "--explain-plan", "Main.reach-step", "routes.cinch"]);
    assert!(plan.contains("rule Main.reach-step"), "{plan}");
    assert!(plan.contains("user/Main/Reach"), "{plan}");
    assert!(plan.contains("user/Main/Hop"), "{plan}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_inspection_errors_are_clear_and_nonzero() {
    let dir = fixture_project();

    let (code, _, stderr) = meta(&dir, &["inspect", "NoSuchTable", "routes.cinch"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("unknown meta table or lattice `NoSuchTable`"), "{stderr}");

    let (code, _, stderr) = meta(&dir, &["query", "do { r <- ", "routes.cinch"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("cinch meta query:"), "{stderr}");

    let (code, _, stderr) = meta(&dir, &["inspect", "Route", "--filter", "nope=1", "routes.cinch"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("has no column `nope`"), "{stderr}");

    let (code, _, stderr) = meta(&dir, &["explain", "Reach", "9,9", "routes.cinch"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("no row matching"), "{stderr}");

    let (code, _, stderr) = meta(&dir, &["stats", "--explain-plan", "no-such-rule", "routes.cinch"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("unknown meta rule `no-such-rule`"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_explain_renders_a_2000_level_proof_tree_on_a_small_stack() {
    let dir = project_with("deep-chain.cinch");
    let file = dir.join("deep-chain.cinch");
    // Rendering the tree runs in this thread, not the CLI process's main
    // thread, so the 2 MiB stack is the one the recursion actually uses. The
    // checker gets its own small-stack thread for the same reason.
    let checked = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            cinch::meta_cli::load_inspection(&file).expect("check deep-chain fixture")
        })
        .expect("spawn small-stack thread")
        .join()
        .expect("checking thread did not panic");

    let rendered = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let out = cinch::meta_cli::explain_row(&checked, "Chain", "2000,1999")
                .expect("render the deep proof tree");
            (out, checked)
        })
        .expect("spawn small-stack thread")
        .join()
        .expect("rendering thread did not panic");
    let (stdout, checked) = rendered;

    assert!(
        stdout.contains("user/Main/Chain 2000, 1999"),
        "wrong root row:\n{}",
        stdout.lines().next().unwrap_or("")
    );
    // The chain is proven level by level, not truncated at a fixed depth.
    assert_eq!(
        stdout.matches("<- rule chain-step").count(),
        2000,
        "expected 2000 levels"
    );
    // Level 0 is a `fact`, so the deepest level prints its premise row only.
    assert!(
        stdout.contains("user/Main/Chain {0, 0}"),
        "the chain does not reach its seed row"
    );
    // Indentation is clamped so a deep tree stays linear in size, not quadratic.
    let widest = stdout.lines().map(|l| l.len()).max().unwrap_or(0);
    assert!(
        widest < 400,
        "a 2000-level tree grew to {widest} columns per line"
    );
    drop(checked);
    let _ = std::fs::remove_dir_all(&dir);
}

// --------------------------------------------------------------- meta diff

/// A git repository holding one fixture project, committed at `base` and
/// then again at `head` with `head_source`.
///
/// The test builds the repository itself rather than reaching into this
/// checkout's history: the diff is over one file's converged tables, so the
/// repository only has to contain that file and its manifest.
fn git_project(base_source: &str, head_source: &str) -> PathBuf {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let n = CTR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("cinch_meta_diff_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create repo dir");
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .current_dir(&dir)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q", "."]);
    std::fs::write(
        dir.join(".cinchpkg"),
        r#"{
  "schema": 2,
  "name": "acme/meta-diff-fixture",
  "version": "0.1.0",
  "modules": [ { "path": "routes.cinch", "name": "Main", "exposed": true } ]
}"#,
    )
    .unwrap();
    let commit = |source: &str, message: &str| {
        std::fs::write(dir.join("routes.cinch"), source).expect("write fixture");
        git(&["add", "-A"]);
        git(&[
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "user.name=test",
            "commit",
            "-qm",
            message,
        ]);
    };
    commit(base_source, "base");
    commit(head_source, "head");
    dir
}

const DIFF_BASE: &str = "\
#[key(name)]
meta table Route = { name: String, handler: Symbol }
fact Route { name = \"/a\", handler = 'alpha }
main: Int
main = 0
";

const DIFF_HEAD: &str = "\
#[key(name)]
meta table Route = { name: String, handler: Symbol }
fact Route { name = \"/a\", handler = 'alpha }
fact Route { name = \"/b\", handler = 'beta }
main: Int
main = 0
";

#[test]
fn meta_diff_between_two_git_revisions_reports_added_rows() {
    let dir = git_project(DIFF_BASE, DIFF_HEAD);
    let text = ok(&dir, &["diff", "HEAD~1..HEAD", "routes.cinch"]);
    // The new route appears, and nothing else: the base row is unchanged,
    // and the line shifts the second fact caused are not semantic changes.
    assert_eq!(text.trim(), "+ user/Main/Route: \"/b\", 'beta", "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_diff_between_identical_revisions_reports_no_differences() {
    let dir = git_project(DIFF_BASE, DIFF_HEAD);
    let text = ok(&dir, &["diff", "HEAD..HEAD", "routes.cinch"]);
    assert_eq!(text.trim(), "no table differences", "{text}");
    // The three-word spelling names the same range.
    let spaced = ok(&dir, &["diff", "HEAD~1", "HEAD", "routes.cinch"]);
    assert_eq!(spaced.trim(), "+ user/Main/Route: \"/b\", 'beta", "{spaced}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn meta_diff_rejects_a_malformed_range() {
    let dir = git_project(DIFF_BASE, DIFF_HEAD);
    let (code, _, stderr) = meta(&dir, &["diff", "HEAD", "routes.cinch"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("is not a revision range"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
