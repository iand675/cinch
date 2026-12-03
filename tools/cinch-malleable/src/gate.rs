//! Frozen, out-of-tree verification: neither source nor compiler may change.
use crate::engine::{integer, string};
use cinch_bootstrap::{
    bootstrap,
    json::{self, obj, Json},
    sha256,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};
const PARTS: [&str; 8] = [
    "compiler",
    "seed",
    "tooling",
    "examples",
    "specifications",
    "design",
    "experiments",
    "tools",
];
fn skip(relative: &Path) -> bool {
    relative.components().any(|c| {
        matches!(
            c.as_os_str().to_str(),
            Some("target" | "__pycache__" | "node_modules" | ".DS_Store" | ".generated")
        )
    }) || relative.starts_with("design/brand")
        || (relative
            .parent()
            .is_some_and(|p| p == Path::new("experiments/malleable-syntax/editor"))
            && relative
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("tree-sitter-"))
}
fn walk(
    root: &Path,
    path: &Path,
    relative: &Path,
    active: &mut BTreeSet<PathBuf>,
    out: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    if skip(relative) {
        return Ok(());
    }
    let actual = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !actual.starts_with(root) {
        return Err(format!("input symlink escapes source: {}", path.display()));
    }
    if actual.is_dir() {
        if !active.insert(actual.clone()) {
            return Err(format!("input symlink cycle: {}", path.display()));
        }
        let mut entries = fs::read_dir(path)
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            walk(root, &e.path(), &relative.join(e.file_name()), active, out)?
        }
        active.remove(&actual);
    } else if actual.is_file() {
        out.insert(
            relative.to_string_lossy().replace('\\', "/"),
            sha256::file_hash(&actual).map_err(|e| e.to_string())?,
        );
    } else {
        return Err(format!("unsupported input file: {}", path.display()));
    }
    Ok(())
}
pub fn inputs(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut out = BTreeMap::new();
    for part in PARTS
        .into_iter()
        .chain(["README.md", "overview.md", "manifest.json", "SHA256SUMS"])
    {
        if root.join(part).exists() {
            walk(
                &root,
                &root.join(part),
                Path::new(part),
                &mut BTreeSet::new(),
                &mut out,
            )?
        }
    }
    Ok(out)
}
fn copy_tree(
    root: &Path,
    source: &Path,
    target: &Path,
    relative: &Path,
    active: &mut BTreeSet<PathBuf>,
) -> Result<(), String> {
    if skip(relative) {
        return Ok(());
    }
    let canonical = source.canonicalize().map_err(|e| e.to_string())?;
    if !canonical.starts_with(root) {
        return Err(format!("copy input escapes source: {}", source.display()));
    }
    if canonical.is_dir() {
        if !active.insert(canonical.clone()) {
            return Err("copy input symlink cycle".into());
        }
        fs::create_dir_all(target).map_err(|e| e.to_string())?;
        for e in fs::read_dir(source).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            copy_tree(
                root,
                &e.path(),
                &target.join(e.file_name()),
                &relative.join(e.file_name()),
                active,
            )?
        }
        active.remove(&canonical);
    } else {
        if let Some(p) = target.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?
        }
        fs::copy(source, target).map_err(|e| e.to_string())?;
    }
    Ok(())
}
pub fn copy_inputs(source: &Path, workspace: &Path) -> Result<(), String> {
    let root = source.canonicalize().map_err(|e| e.to_string())?;
    for name in [
        "experiments/malleable-syntax",
        "tooling/tree-sitter-cinch",
        "tooling/editors",
    ] {
        copy_tree(
            &root,
            &root.join(name),
            &workspace.join(name),
            Path::new(name),
            &mut BTreeSet::new(),
        )?
    }
    Ok(())
}
// Resolve existing symlinks before handling `..`, including a not-yet-created
// suffix. Lexical starts_with alone can otherwise allow evidence inside source.
fn output_path(path: &Path) -> Result<PathBuf, String> {
    use std::path::Component;
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut resolved = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => (),
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other.as_os_str()),
        }
        match fs::symlink_metadata(&resolved) {
            Ok(_) => resolved = resolved.canonicalize().map_err(|e| e.to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(resolved)
}
pub fn complete(report: &Json, code: i32) -> bool {
    let Some(suites) = report.get("suites").and_then(Json::as_object) else {
        return false;
    };
    code == 0
        && report.get_str("status") == Some("passed")
        && report.get_u64("skipped") == Some(0)
        && [("engine", 20), ("editor", 8), ("lsp", 9), ("native", 2)]
            .iter()
            .all(|(name, min)| {
                suites
                    .get(*name)
                    .and_then(Json::as_u64)
                    .is_some_and(|n| n >= *min)
            })
}
pub fn verify(source: &Path, evidence: &Path, compiler: &Path) -> Result<i32, String> {
    let source = source.canonicalize().map_err(|e| e.to_string())?;
    let compiler = compiler
        .canonicalize()
        .map_err(|e| format!("build frozen compiler first: {e}"))?;
    let evidence = output_path(evidence)?;
    if evidence.starts_with(&source) {
        return Err("experiment evidence must be outside the source tree".into());
    }
    if evidence.exists()
        && fs::read_dir(&evidence)
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
    {
        return Err("experiment evidence already exists".into());
    }
    if !compiler.is_file() {
        return Err("build the frozen source compiler before running syntax experiments".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(&compiler)
            .map_err(|e| e.to_string())?
            .permissions()
            .mode()
            & 0o111
            == 0
        {
            return Err("frozen compiler is not executable".into());
        }
    }
    let before = inputs(&source)?;
    let compiler_hash = sha256::file_hash(&compiler).map_err(|e| e.to_string())?;
    fs::create_dir_all(&evidence).map_err(|e| e.to_string())?;
    let workspace = evidence.join("work");
    fs::create_dir(&workspace).map_err(|e| e.to_string())?;
    copy_inputs(&source, &workspace)?;
    let suite = workspace.join("experiments/malleable-syntax");
    let report_path = evidence.join("suite.json");
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let args = vec![
        "test".to_owned(),
        "--here".into(),
        suite.to_string_lossy().into_owned(),
        "--report".into(),
        report_path.to_string_lossy().into_owned(),
    ];
    let result = Command::new(&executable)
        .args(&args)
        .current_dir(&workspace)
        .envs(bootstrap::environment()?)
        .env("CINCH_EXPERIMENT_COMPILER", &compiler)
        .output()
        .map_err(|e| e.to_string())?;
    let mut log = result.stdout.clone();
    log.extend_from_slice(&result.stderr);
    fs::write(evidence.join("tests.log"), &log).map_err(|e| e.to_string())?;
    let mut report = fs::read_to_string(&report_path)
        .ok()
        .and_then(|s| json::parse(&s).ok())
        .unwrap_or_else(|| {
            obj([
                ("status", string("failed")),
                ("tests", integer(0)),
                ("skipped", integer(0)),
            ])
        });
    let code = result.status.code().unwrap_or(1);
    let unchanged = inputs(&source)? == before
        && sha256::file_hash(&compiler).map_err(|e| e.to_string())? == compiler_hash;
    let passed = complete(&report, code) && unchanged;
    let files = Json::Object(before.iter().map(|(p, h)| (p.clone(), string(h))).collect());
    let verifier_inputs = Json::Object(
        before
            .iter()
            .filter(|(p, _)| {
                *p == "tools/cinch-malleable/Cargo.toml"
                    || *p == "tools/cinch-malleable/Cargo.lock"
                    || p.starts_with("tools/cinch-malleable/src/")
            })
            .map(|(p, h)| (p.clone(), string(h)))
            .collect(),
    );
    let verifier_hash = sha256::file_hash(&executable).map_err(|e| e.to_string())?;
    let experiment_inputs = Json::Object(
        before
            .iter()
            .filter(|(p, _)| p.starts_with("experiments/malleable-syntax/"))
            .map(|(p, h)| (p.clone(), string(h)))
            .collect(),
    );
    let object = report.as_object_mut().ok_or("invalid suite report")?;
    for (k, v) in [
        ("status", string(if passed { "passed" } else { "failed" })),
        ("exit_code", Json::Int(code as i128)),
        (
            "source_sha256",
            string(sha256::digest(files.to_python_default().as_bytes())),
        ),
        ("compiler_sha256", string(compiler_hash)),
        ("compiler", string(compiler.to_string_lossy())),
        ("source_unchanged", Json::Bool(unchanged)),
        ("experiment_inputs", experiment_inputs),
        ("verifier_inputs", verifier_inputs),
        ("verifier_sha256", string(verifier_hash)),
        ("verifier_path", string(executable.to_string_lossy())),
        (
            "positive_programs",
            integer(
                crate::drive::files(&suite.join("examples"), "cinch")
                    .map_err(|e| e.to_string())?
                    .len(),
            ),
        ),
        (
            "negative_programs",
            integer(
                crate::drive::files(&suite.join("examples/negative"), "cinch")
                    .map_err(|e| e.to_string())?
                    .len(),
            ),
        ),
        (
            "syntax_libraries",
            integer(
                crate::drive::files(&suite.join("syntax"), "json")
                    .map_err(|e| e.to_string())?
                    .len(),
            ),
        ),
        (
            "command",
            Json::Array(
                std::iter::once(executable.to_string_lossy().into_owned())
                    .chain(args)
                    .map(string)
                    .collect(),
            ),
        ),
        ("bootstrap_achieved", Json::Bool(false)),
    ] {
        object.insert(k.into(), v);
    }
    bootstrap::write_json(&evidence.join("results.json"), &report)?;
    print!("{}", String::from_utf8_lossy(&log));
    println!(
        "syntax experiments: {}; {} tests, 0 skipped",
        if passed { "passed" } else { "failed" },
        report.get_u64("tests").unwrap_or(0)
    );
    Ok(if passed { 0 } else { 1 })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn immutable_inputs_detect_changes_and_ignore_generated() {
        let s = crate::Scratch::new("malleable-inputs").unwrap();
        let p = s.path.join("experiments/malleable-syntax/poc.sh");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "checked experiment").unwrap();
        let before = inputs(&s.path).unwrap();
        for name in [
            "examples/.generated/Main.cinch",
            "editor/tree-sitter-cinch-project/src/parser.c",
        ] {
            let p = s.path.join("experiments/malleable-syntax").join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "derived").unwrap();
        }
        assert_eq!(inputs(&s.path).unwrap(), before);
        fs::write(p, "changed experiment").unwrap();
        assert_ne!(inputs(&s.path).unwrap(), before);
    }
    #[test]
    fn empty_skipped_failed_and_partial_suites_never_pass() {
        let valid = obj([
            ("status", string("passed")),
            ("skipped", integer(0)),
            (
                "suites",
                obj([
                    ("engine", integer(20)),
                    ("editor", integer(8)),
                    ("lsp", integer(9)),
                    ("native", integer(2)),
                ]),
            ),
        ]);
        assert!(complete(&valid, 0));
        assert!(!complete(&valid, 1));
        assert!(!complete(&Json::Null, 0));
        let mut bad = valid.clone();
        bad.as_object_mut()
            .unwrap()
            .insert("skipped".into(), integer(1));
        assert!(!complete(&bad, 0));
        let mut bad = valid;
        bad.as_object_mut()
            .unwrap()
            .get_mut("suites")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove("native");
        assert!(!complete(&bad, 0));
    }
    #[cfg(unix)]
    #[test]
    fn escaping_symlink_and_cycle_fail() {
        use std::os::unix::fs::symlink;
        let s = crate::Scratch::new("malleable-symlink").unwrap();
        fs::create_dir(s.path.join("tools")).unwrap();
        symlink("/", s.path.join("tools/escape")).unwrap();
        assert!(inputs(&s.path).is_err());
        fs::remove_file(s.path.join("tools/escape")).unwrap();
        symlink(".", s.path.join("tools/cycle")).unwrap();
        assert!(inputs(&s.path).is_err());
    }
    #[test]
    fn evidence_inside_source_fails_before_mutation() {
        let s = crate::Scratch::new("malleable-evidence").unwrap();
        let result = verify(
            &s.path,
            &s.path.join("evidence"),
            &std::env::current_exe().unwrap(),
        );
        assert!(result.unwrap_err().contains("outside"));
        assert!(!s.path.join("evidence").exists());
    }
}

#[cfg(test)]
mod path_tests {
    #[test]
    fn nonexistent_parent_components_cannot_escape_evidence_boundary() {
        let s = crate::Scratch::new("malleable-output-path").unwrap();
        let alias = s.path.join("missing/../evidence");
        let result = super::verify(&s.path, &alias, &std::env::current_exe().unwrap());
        assert!(result.unwrap_err().contains("outside"));
        assert!(!s.path.join("missing").exists());
    }
}
