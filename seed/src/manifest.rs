//! Package and workspace manifest parsing and serialization (`package.toml`
//! and `packages.toml`).
//!
//! Manifests are authored in TOML and bridged to canonical JSON for
//! `package_id` hashing, lockfile interoperability, and registry payloads.

use crate::interface::JsonValue;
use crate::{Error, Result};
use serde::ser::{SerializeMap, SerializeSeq};
use serde::Serialize;
use serde_json::{Map as JsonMap, Value};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// Single-package manifest filename.
pub const PACKAGE_MANIFEST: &str = "package.toml";

/// Multi-package / workspace manifest filename.
pub const WORKSPACE_MANIFEST: &str = "packages.toml";

/// Validate a `package.toml` `license` field as an SPDX 2.x license expression
/// (e.g. `"Apache-2.0 WITH LLVM-exception"`, `"MIT OR Apache-2.0"`,
/// `"(MIT OR Apache-2.0) AND BSD-3-Clause"`).
pub fn validate_spdx_expression(expr: &str) -> Result<()> {
    let tokens = tokenize_spdx(expr)?;
    if tokens.is_empty() {
        return Err(Error::plain(
            "package manifest: `license` must be a non-empty SPDX license expression",
        ));
    }
    let mut pos = 0;
    parse_spdx_or(&tokens, &mut pos, expr)?;
    if pos != tokens.len() {
        return Err(Error::plain(format!(
            "package manifest: invalid SPDX `license` expression `{expr}`: unexpected token `{}`",
            tokens[pos]
        )));
    }
    Ok(())
}

/// Validate a `package.toml` `license-file` field as a normalized
/// package-relative path (no leading `/`, no `\`, no `.` / `..` / empty segments).
pub fn validate_license_file_path(path: &str) -> Result<PathBuf> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(Error::plain(
            "package manifest: `license-file` must not be empty",
        ));
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || trimmed.contains('\\') {
        return Err(Error::plain(format!(
            "package manifest: `license-file` `{trimmed}` must be a package-relative path"
        )));
    }
    if trimmed
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(Error::plain(format!(
            "package manifest: `license-file` `{trimmed}` must not contain `.`, `..`, or empty segments"
        )));
    }
    let mut normalized = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => normalized.push(seg),
            _ => {
                return Err(Error::plain(format!(
                    "package manifest: `license-file` `{trimmed}` must be a normalized relative path"
                )));
            }
        }
    }
    Ok(normalized)
}

fn tokenize_spdx(expr: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let bytes = expr.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
        } else if b == b'(' || b == b')' || b == b'+' {
            out.push((b as char).to_string());
            i += 1;
        } else if b.is_ascii_alphanumeric() || b == b'-' || b == b'.' {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'.')
            {
                i += 1;
            }
            out.push(expr[start..i].to_string());
        } else {
            return Err(Error::plain(format!(
                "package manifest: invalid character `{}` in SPDX `license` expression `{expr}`",
                expr[i..].chars().next().unwrap_or('?')
            )));
        }
    }
    Ok(out)
}

fn is_spdx_id(tok: &str) -> bool {
    !matches!(tok, "AND" | "OR" | "WITH" | "(" | ")" | "+")
        && tok
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphanumeric())
}

fn parse_spdx_or(tokens: &[String], pos: &mut usize, raw: &str) -> Result<()> {
    parse_spdx_and(tokens, pos, raw)?;
    while tokens.get(*pos).map(String::as_str) == Some("OR") {
        *pos += 1;
        parse_spdx_and(tokens, pos, raw)?;
    }
    Ok(())
}

fn parse_spdx_and(tokens: &[String], pos: &mut usize, raw: &str) -> Result<()> {
    parse_spdx_atom(tokens, pos, raw)?;
    while tokens.get(*pos).map(String::as_str) == Some("AND") {
        *pos += 1;
        parse_spdx_atom(tokens, pos, raw)?;
    }
    Ok(())
}

fn parse_spdx_atom(tokens: &[String], pos: &mut usize, raw: &str) -> Result<()> {
    let Some(tok) = tokens.get(*pos).map(String::as_str) else {
        return Err(Error::plain(format!(
            "package manifest: unexpected end of SPDX `license` expression `{raw}`"
        )));
    };
    if tok == "(" {
        *pos += 1;
        parse_spdx_or(tokens, pos, raw)?;
        if tokens.get(*pos).map(String::as_str) != Some(")") {
            return Err(Error::plain(format!(
                "package manifest: unclosed `(` in SPDX `license` expression `{raw}`"
            )));
        }
        *pos += 1;
        return Ok(());
    }
    if !is_spdx_id(tok) {
        return Err(Error::plain(format!(
            "package manifest: expected license identifier in SPDX `license` expression `{raw}`, found `{tok}`"
        )));
    }
    *pos += 1;
    if tokens.get(*pos).map(String::as_str) == Some("+") {
        *pos += 1;
    }
    if tokens.get(*pos).map(String::as_str) == Some("WITH") {
        *pos += 1;
        match tokens.get(*pos).map(String::as_str) {
            Some(exc) if is_spdx_id(exc) => *pos += 1,
            Some(other) => {
                return Err(Error::plain(format!(
                    "package manifest: expected exception identifier after `WITH` in SPDX `license` expression `{raw}`, found `{other}`"
                )));
            }
            None => {
                return Err(Error::plain(format!(
                    "package manifest: expected exception identifier after `WITH` in SPDX `license` expression `{raw}`"
                )));
            }
        }
    }
    Ok(())
}

/// Parse a TOML package manifest into its normalized `serde_json::Value`
/// representation.
///
/// Both `[[dependencies]]` arrays of tables (1:1 with canonical JSON) and
/// ergonomic `[dependencies]` tables keyed by package name are accepted:
///
/// - `"ns/pkg" = "^1.0"` -> `{"name": "ns/pkg", "version": "^1.0"}`
/// - `"ns/pkg" = { version = "^1.0" }` -> `{"name": "ns/pkg", "version": "^1.0"}`
/// - `"ns/pkg" = { path = "../pkg" }` -> `{"name": "ns/pkg", "source": "path", "path": "../pkg"}`
/// - `"ns/pkg" = { git = "https://...", rev = "..." }` -> `{"name": "ns/pkg", "source": "git", "url": "https://...", "rev": "..."}`
///
/// Table-form `[dependencies]` entries are projected to a JSON array sorted by
/// `name`.
pub fn parse_manifest_json(text: &str) -> Result<Value> {
    let table: toml::Table = toml::from_str(text)
        .map_err(|e| Error::plain(format!("package manifest: invalid TOML: {e}")))?;
    toml_table_to_manifest_json(table)
}

/// Parse a TOML package manifest into `crate::interface::JsonValue` for the
/// compiler driver's `Package::parse`.
pub(crate) fn parse_manifest_interface_json(text: &str) -> Result<JsonValue> {
    let json = parse_manifest_json(text)?;
    json_to_interface_value(&json)
}

/// Serialize a manifest `serde_json::Value` to clean, deterministic canonical
/// TOML. Round-trips with [`parse_manifest_json`]:
/// `parse_manifest_json(&manifest_to_toml(&v)?) == v`.
pub fn manifest_to_toml(value: &Value) -> Result<String> {
    if !value.is_object() {
        return Err(Error::plain(
            "package manifest: cannot serialize non-object manifest to TOML",
        ));
    }
    let toml_val = json_to_toml_value(value)?;
    toml::to_string_pretty(&TablesLast(&toml_val))
        .map_err(|e| Error::plain(format!("package manifest: failed to serialize TOML: {e}")))
}

/// Parsed `packages.toml` workspace manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceManifest {
    pub members: Vec<String>,
    pub exclude: Vec<String>,
    pub dependencies: BTreeMap<String, Value>,
    pub inline_packages: Vec<(PathBuf, Value)>,
}

impl WorkspaceManifest {
    /// Parse a `packages.toml` workspace manifest.
    ///
    /// Accepts `[workspace]` with `members` (and optional `exclude`,
    /// `dependencies`), or top-level `members` (and optional `exclude`), plus
    /// optional inline `[[packages]]` entries.
    pub fn parse(text: &str) -> Result<WorkspaceManifest> {
        let mut root: toml::Table = toml::from_str(text)
            .map_err(|e| Error::plain(format!("workspace manifest: invalid TOML: {e}")))?;

        for key in root.keys() {
            if !matches!(
                key.as_str(),
                "workspace" | "members" | "exclude" | "packages"
            ) {
                return Err(Error::plain(format!(
                    "workspace manifest: unknown key `{key}` (allowed: workspace, members, exclude, packages)"
                )));
            }
        }

        let top_members = root.remove("members");
        let top_exclude = root.remove("exclude");
        let raw_packages = root.remove("packages");
        let raw_workspace = root.remove("workspace");

        let (ws_members, ws_exclude, ws_deps) = match raw_workspace {
            None => (None, None, None),
            Some(toml::Value::Table(mut ws)) => {
                for key in ws.keys() {
                    if !matches!(key.as_str(), "members" | "exclude" | "dependencies") {
                        return Err(Error::plain(format!(
                            "workspace manifest: [workspace] has unknown key `{key}` (allowed: members, exclude, dependencies)"
                        )));
                    }
                }
                (
                    ws.remove("members"),
                    ws.remove("exclude"),
                    ws.remove("dependencies"),
                )
            }
            Some(_) => {
                return Err(Error::plain(
                    "workspace manifest: `workspace` must be a table",
                ))
            }
        };

        if top_members.is_some() && ws_members.is_some() {
            return Err(Error::plain(
                "workspace manifest: specify `members` either at top level or under `[workspace]`, not both",
            ));
        }
        if top_exclude.is_some() && ws_exclude.is_some() {
            return Err(Error::plain(
                "workspace manifest: specify `exclude` either at top level or under `[workspace]`, not both",
            ));
        }

        let members = match ws_members.or(top_members) {
            None => Vec::new(),
            Some(v) => parse_string_list(v, "workspace manifest: `members`")?,
        };
        for m in &members {
            validate_member_pattern(m)?;
        }

        let exclude = match ws_exclude.or(top_exclude) {
            None => Vec::new(),
            Some(v) => parse_string_list(v, "workspace manifest: `exclude`")?,
        };

        let mut dependencies = BTreeMap::new();
        if let Some(deps_val) = ws_deps {
            let deps_tbl = match deps_val {
                toml::Value::Table(t) => t,
                _ => {
                    return Err(Error::plain(
                        "workspace manifest: `[workspace.dependencies]` must be a table",
                    ))
                }
            };
            for (dep_name, dep_val) in deps_tbl {
                let normalized = normalize_dependency_value(&dep_name, dep_val)?;
                dependencies.insert(dep_name, normalized);
            }
        }

        let mut inline_packages = Vec::new();
        if let Some(pkgs_val) = raw_packages {
            let pkgs = match pkgs_val {
                toml::Value::Array(arr) => arr,
                _ => {
                    return Err(Error::plain(
                        "workspace manifest: `packages` must be an array of tables",
                    ))
                }
            };
            for (i, item) in pkgs.into_iter().enumerate() {
                let mut tbl = match item {
                    toml::Value::Table(t) => t,
                    _ => {
                        return Err(Error::plain(format!(
                            "workspace manifest: `packages[{i}]` must be a table"
                        )))
                    }
                };
                let dir_val = tbl.remove("dir");
                let root_val = tbl.remove("root");
                if dir_val.is_some() && root_val.is_some() {
                    return Err(Error::plain(format!(
                        "workspace manifest: `packages[{i}]` cannot set both `dir` and `root`"
                    )));
                }
                let rel_dir = match dir_val.or(root_val) {
                    None => PathBuf::from("."),
                    Some(toml::Value::String(s)) => {
                        if s.is_empty() {
                            return Err(Error::plain(format!(
                                "workspace manifest: `packages[{i}]` dir/root must not be empty"
                            )));
                        }
                        validate_relative_dir(&s, &format!("packages[{i}]"))?;
                        PathBuf::from(s)
                    }
                    Some(_) => {
                        return Err(Error::plain(format!(
                            "workspace manifest: `packages[{i}]` dir/root must be a string"
                        )))
                    }
                };
                let pkg_json = toml_table_to_manifest_json(tbl)?;
                inline_packages.push((rel_dir, pkg_json));
            }
        }

        Ok(WorkspaceManifest {
            members,
            exclude,
            dependencies,
            inline_packages,
        })
    }

    /// Expand `members` relative to `workspace_root`, applying `exclude`
    /// filters and supporting simple trailing `/*` directory globs (as well as
    /// `"*"`).
    pub fn expand_members(&self, workspace_root: &Path) -> Result<Vec<PathBuf>> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        for pattern in &self.members {
            if pattern == "*" || pattern.ends_with("/*") {
                let parent = if pattern == "*" {
                    workspace_root.to_path_buf()
                } else {
                    workspace_root.join(pattern.trim_end_matches("/*"))
                };
                if parent.is_dir() {
                    let mut children: Vec<PathBuf> = std::fs::read_dir(&parent)
                        .map_err(|e| Error::plain(format!("{}: {e}", parent.display())))?
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|p| p.is_dir() && p.join(PACKAGE_MANIFEST).is_file())
                        .collect();
                    children.sort();
                    candidates.extend(children);
                }
            } else if pattern == "." {
                candidates.push(workspace_root.to_path_buf());
            } else {
                candidates.push(workspace_root.join(pattern));
            }
        }

        let mut excluded: Vec<PathBuf> = Vec::new();
        let mut excluded_prefixes: Vec<PathBuf> = Vec::new();
        for pattern in &self.exclude {
            if pattern == "*" {
                excluded_prefixes.push(workspace_root.to_path_buf());
            } else if let Some(prefix) = pattern.strip_suffix("/*") {
                excluded_prefixes.push(workspace_root.join(prefix));
            } else if pattern == "." {
                excluded.push(workspace_root.to_path_buf());
            } else {
                excluded.push(workspace_root.join(pattern));
            }
        }

        let mut out: Vec<PathBuf> = Vec::new();
        let mut seen: Vec<PathBuf> = Vec::new();
        for dir in candidates {
            let is_excluded = excluded.iter().any(|ex| same_path(&dir, ex))
                || excluded_prefixes.iter().any(|pref| {
                    dir.parent()
                        .map(|p| same_path(p, pref))
                        .unwrap_or(false)
                });
            if is_excluded {
                continue;
            }
            if seen.iter().any(|prev| same_path(prev, &dir)) {
                continue;
            }
            seen.push(dir.clone());
            out.push(dir);
        }
        out.sort();
        Ok(out)
    }

    /// Resolve any `{ workspace = true }` dependency entries in a member
    /// manifest against `[workspace.dependencies]`.
    pub fn resolve_member_dependencies(
        &self,
        member_dir: &Path,
        workspace_root: &Path,
        manifest: &mut Value,
    ) -> Result<()> {
        let Some(deps) = manifest.get_mut("dependencies").and_then(Value::as_array_mut) else {
            return Ok(());
        };
        for dep in deps.iter_mut() {
            let is_ws = dep
                .get("workspace")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !is_ws {
                continue;
            }
            let name = dep
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::plain("workspace dependency entry has no `name`"))?
                .to_string();
            let ws_entry = self.dependencies.get(&name).ok_or_else(|| {
                Error::plain(format!(
                    "dependency `{name}` sets `workspace = true`, but `[workspace.dependencies]` does not define `{name}`"
                ))
            })?;
            let mut resolved = ws_entry
                .as_object()
                .cloned()
                .ok_or_else(|| Error::plain(format!("invalid workspace dependency `{name}`")))?;

            // Rebase relative path dependencies from the workspace root to the member directory.
            if resolved.get("source").and_then(Value::as_str) == Some("path") {
                if let Some(ws_path) = resolved.get("path").and_then(Value::as_str) {
                    if !Path::new(ws_path).is_absolute() {
                        let target = workspace_root.join(ws_path);
                        let rebased = relative_path(member_dir, &target)
                            .unwrap_or(target)
                            .to_string_lossy()
                            .into_owned();
                        resolved.insert("path".to_string(), Value::String(rebased));
                    }
                }
            }

            if let Some(orig) = dep.as_object() {
                for (k, v) in orig {
                    if k != "name" && k != "workspace" {
                        resolved.insert(k.clone(), v.clone());
                    }
                }
            }
            *dep = Value::Object(resolved);
        }
        Ok(())
    }
}

/// Return true when `dir` directly contains `package.toml` or `packages.toml`.
pub fn has_manifest(dir: &Path) -> bool {
    dir.join(PACKAGE_MANIFEST).is_file() || dir.join(WORKSPACE_MANIFEST).is_file()
}

/// Walk `dir.ancestors()` and return the first ancestor containing
/// `package.toml` or `packages.toml`.
pub fn find_project_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .find(|anc| has_manifest(anc))
        .map(|p| p.to_path_buf())
}

/// Walk `dir.ancestors()` to find an enclosing `packages.toml` workspace that
/// either sits directly at `dir` or lists `dir` as a member or inline package.
pub fn find_enclosing_workspace(dir: &Path) -> Option<PathBuf> {
    for anc in dir.ancestors() {
        let ws_path = anc.join(WORKSPACE_MANIFEST);
        if !ws_path.is_file() {
            continue;
        }
        if same_path(anc, dir) {
            return Some(anc.to_path_buf());
        }
        let Ok(text) = std::fs::read_to_string(&ws_path) else {
            continue;
        };
        let Ok(ws) = WorkspaceManifest::parse(&text) else {
            continue;
        };
        if let Ok(members) = ws.expand_members(anc) {
            if members.iter().any(|m| same_path(m, dir)) {
                return Some(anc.to_path_buf());
            }
        }
        if ws.inline_packages.iter().any(|(rel, _)| {
            let pkg_dir = if rel == Path::new(".") {
                anc.to_path_buf()
            } else {
                anc.join(rel)
            };
            same_path(&pkg_dir, dir)
        }) {
            return Some(anc.to_path_buf());
        }
    }
    None
}

fn same_path(left: &Path, right: &Path) -> bool {
    match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
        (Ok(a), Ok(b)) => a == b,
        _ => left == right,
    }
}

fn relative_path(from: &Path, to: &Path) -> Option<PathBuf> {
    let from_canon = std::fs::canonicalize(from).unwrap_or_else(|_| from.to_path_buf());
    let to_canon = std::fs::canonicalize(to).unwrap_or_else(|_| to.to_path_buf());
    let from_comps: Vec<_> = from_canon.components().collect();
    let to_comps: Vec<_> = to_canon.components().collect();
    let mut common = 0usize;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }
    if common == 0 && from_canon.is_absolute() != to_canon.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for comp in &from_comps[common..] {
        if matches!(comp, Component::Normal(_)) {
            out.push("..");
        }
    }
    for comp in &to_comps[common..] {
        out.push(comp.as_os_str());
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    Some(out)
}

fn parse_string_list(val: toml::Value, context: &str) -> Result<Vec<String>> {
    let items = match val {
        toml::Value::Array(arr) => arr,
        _ => return Err(Error::plain(format!("{context} must be an array of strings"))),
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            toml::Value::String(s) => out.push(s),
            _ => return Err(Error::plain(format!("{context} entries must be strings"))),
        }
    }
    Ok(out)
}

fn validate_member_pattern(pattern: &str) -> Result<()> {
    if pattern.is_empty() {
        return Err(Error::plain(
            "workspace manifest: member path must not be empty",
        ));
    }
    if pattern == "*" {
        return Ok(());
    }
    let check = pattern.strip_suffix("/*").unwrap_or(pattern);
    validate_relative_dir(check, "member")
}

fn validate_relative_dir(dir: &str, label: &str) -> Result<()> {
    let path = Path::new(dir);
    if path.is_absolute() {
        return Err(Error::plain(format!(
            "workspace manifest: {label} path `{dir}` must be relative"
        )));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
            return Err(Error::plain(format!(
                "workspace manifest: {label} path `{dir}` must stay inside the workspace"
            )));
        }
    }
    Ok(())
}

fn toml_table_to_manifest_json(table: toml::Table) -> Result<Value> {
    let mut out = JsonMap::new();
    for (key, value) in table {
        if key == "dependencies" {
            let normalized = match value {
                toml::Value::Array(items) => {
                    let mut arr = Vec::with_capacity(items.len());
                    for item in items {
                        arr.push(toml_value_to_json(item)?);
                    }
                    Value::Array(arr)
                }
                toml::Value::Table(deps_table) => normalize_dependencies_table(deps_table)?,
                _ => {
                    return Err(Error::plain(
                        "package manifest: `dependencies` must be an array of tables or a table",
                    ))
                }
            };
            out.insert(key, normalized);
        } else {
            out.insert(key, toml_value_to_json(value)?);
        }
    }
    Ok(Value::Object(out))
}

fn normalize_dependencies_table(deps_table: toml::Table) -> Result<Value> {
    let mut entries: Vec<(String, Value)> = Vec::with_capacity(deps_table.len());
    for (dep_name, dep_val) in deps_table {
        let entry = normalize_dependency_value(&dep_name, dep_val)?;
        entries.push((dep_name, entry));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(Value::Array(entries.into_iter().map(|(_, v)| v).collect()))
}

fn normalize_dependency_value(dep_name: &str, dep_val: toml::Value) -> Result<Value> {
    match dep_val {
        toml::Value::String(version) => {
            let mut obj = JsonMap::new();
            obj.insert("name".to_string(), Value::String(dep_name.to_string()));
            obj.insert("version".to_string(), Value::String(version));
            Ok(Value::Object(obj))
        }
        toml::Value::Table(mut tbl) => {
            let mut obj = JsonMap::new();
            obj.insert("name".to_string(), Value::String(dep_name.to_string()));

            if let Some(explicit_name) = tbl.remove("name") {
                match &explicit_name {
                    toml::Value::String(s) if s == dep_name => {}
                    _ => {
                        return Err(Error::plain(format!(
                            "package manifest: dependency `{dep_name}` has conflicting `name` field"
                        )))
                    }
                }
            }

            if let Some(git_val) = tbl.remove("git") {
                let git_url = match git_val {
                    toml::Value::String(s) => s,
                    _ => {
                        return Err(Error::plain(format!(
                            "package manifest: dependency `{dep_name}` `git` must be a string"
                        )))
                    }
                };
                if tbl.contains_key("path") {
                    return Err(Error::plain(format!(
                        "package manifest: dependency `{dep_name}` cannot specify both `git` and `path`"
                    )));
                }
                if tbl.contains_key("url") {
                    return Err(Error::plain(format!(
                        "package manifest: dependency `{dep_name}` cannot specify both `git` and `url`"
                    )));
                }
                if let Some(src) = tbl.remove("source") {
                    if src.as_str() != Some("git") {
                        return Err(Error::plain(format!(
                            "package manifest: dependency `{dep_name}` specifies `git` with incompatible `source`"
                        )));
                    }
                }
                obj.insert("source".to_string(), Value::String("git".to_string()));
                obj.insert("url".to_string(), Value::String(git_url));
            } else if let Some(path_val) = tbl.remove("path") {
                let path_str = match path_val {
                    toml::Value::String(s) => s,
                    _ => {
                        return Err(Error::plain(format!(
                            "package manifest: dependency `{dep_name}` `path` must be a string"
                        )))
                    }
                };
                if let Some(src) = tbl.remove("source") {
                    if src.as_str() != Some("path") {
                        return Err(Error::plain(format!(
                            "package manifest: dependency `{dep_name}` specifies `path` with incompatible `source`"
                        )));
                    }
                }
                obj.insert("source".to_string(), Value::String("path".to_string()));
                obj.insert("path".to_string(), Value::String(path_str));
            }

            for (k, v) in tbl {
                obj.insert(k, toml_value_to_json(v)?);
            }
            Ok(Value::Object(obj))
        }
        _ => Err(Error::plain(format!(
            "package manifest: dependency `{dep_name}` must be a version string or inline table"
        ))),
    }
}

fn toml_value_to_json(val: toml::Value) -> Result<Value> {
    match val {
        toml::Value::String(s) => Ok(Value::String(s)),
        toml::Value::Integer(i) => Ok(Value::Number(serde_json::Number::from(i))),
        toml::Value::Float(f) => serde_json::Number::from_f64(f)
            .map(Value::Number)
            .ok_or_else(|| {
                Error::plain(format!(
                    "package manifest: non-finite float `{f}` cannot be represented in canonical JSON"
                ))
            }),
        toml::Value::Boolean(b) => Ok(Value::Bool(b)),
        toml::Value::Datetime(dt) => Ok(Value::String(dt.to_string())),
        toml::Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(toml_value_to_json(item)?);
            }
            Ok(Value::Array(out))
        }
        toml::Value::Table(tbl) => {
            let mut map = JsonMap::new();
            for (k, v) in tbl {
                map.insert(k, toml_value_to_json(v)?);
            }
            Ok(Value::Object(map))
        }
    }
}

fn json_to_interface_value(val: &Value) -> Result<JsonValue> {
    match val {
        Value::Null => Ok(JsonValue::Null),
        Value::Bool(b) => Ok(JsonValue::Bool(*b)),
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                Ok(JsonValue::Num(u))
            } else {
                Err(Error::plain(format!(
                    "package manifest: unsupported numeric value `{n}` (expected unsigned integer)"
                )))
            }
        }
        Value::String(s) => Ok(JsonValue::Str(s.clone())),
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_to_interface_value(item)?);
            }
            Ok(JsonValue::Arr(out))
        }
        Value::Object(map) => {
            let mut out = BTreeMap::new();
            for (k, v) in map {
                out.insert(k.clone(), json_to_interface_value(v)?);
            }
            Ok(JsonValue::Obj(out))
        }
    }
}

fn json_to_toml_value(val: &Value) -> Result<toml::Value> {
    match val {
        Value::Null => Err(Error::plain(
            "package manifest: TOML does not support null values",
        )),
        Value::Bool(b) => Ok(toml::Value::Boolean(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(toml::Value::Integer(i))
            } else if let Some(u) = n.as_u64() {
                Err(Error::plain(format!(
                    "package manifest: integer `{u}` exceeds signed 64-bit TOML range"
                )))
            } else if let Some(f) = n.as_f64() {
                Ok(toml::Value::Float(f))
            } else {
                Err(Error::plain(format!(
                    "package manifest: unsupported number `{n}`"
                )))
            }
        }
        Value::String(s) => Ok(toml::Value::String(s.clone())),
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_to_toml_value(item)?);
            }
            Ok(toml::Value::Array(out))
        }
        Value::Object(map) => {
            let mut tbl = toml::Table::new();
            for (k, v) in map {
                tbl.insert(k.clone(), json_to_toml_value(v)?);
            }
            Ok(toml::Value::Table(tbl))
        }
    }
}

fn is_toml_table_section(val: &toml::Value) -> bool {
    match val {
        toml::Value::Table(_) => true,
        toml::Value::Array(arr) => !arr.is_empty() && arr.iter().all(toml::Value::is_table),
        _ => false,
    }
}

/// Wrapper that serializes every TOML table with scalar and non-table keys
/// before subtables and arrays of tables, preventing `ValueAfterTable` errors
/// while preserving deterministic sorted key order within each group.
struct TablesLast<'a>(&'a toml::Value);

impl Serialize for TablesLast<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        match self.0 {
            toml::Value::Table(tbl) => {
                let mut map = serializer.serialize_map(Some(tbl.len()))?;
                for (k, v) in tbl {
                    if !is_toml_table_section(v) {
                        map.serialize_entry(k, &TablesLast(v))?;
                    }
                }
                for (k, v) in tbl {
                    if is_toml_table_section(v) {
                        map.serialize_entry(k, &TablesLast(v))?;
                    }
                }
                map.end()
            }
            toml::Value::Array(arr) => {
                let mut seq = serializer.serialize_seq(Some(arr.len()))?;
                for item in arr {
                    seq.serialize_element(&TablesLast(item))?;
                }
                seq.end()
            }
            other => other.serialize(serializer),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dependencies_shorthand_projects_to_canonical_sorted_array() {
        let shorthand = crate::cinch_corpus::source("src_manifest", "dependencies_shorthand_projects_to_canonical_sorted_array");
        let explicit = crate::cinch_corpus::source("src_manifest", "dependencies_shorthand_projects_to_canonical_sorted_array_2");
        let a = parse_manifest_json(shorthand).expect("parse shorthand");
        let b = parse_manifest_json(explicit).expect("parse explicit");
        assert_eq!(a, b);
        assert_eq!(
            a["dependencies"],
            json!([
                {"name": "a/local", "source": "path", "path": "../local"},
                {"name": "b/exact", "version": "0.2.0"},
                {"name": "m/gitlib", "source": "git", "url": "https://example.com/gitlib.git", "rev": "abc123"},
                {"name": "z/pkg", "version": "^1.0"}
            ])
        );
    }

    #[test]
    fn manifest_to_toml_round_trips_complex_manifest() {
        let original = json!({
            "schema": 2,
            "name": "acme/full",
            "version": "1.2.3",
            "prelude": "none",
            "modules": [
                {"path": "data/core.cinch", "exposed": true},
                {"name": "prelude", "path": "prelude.cinch", "facade": true}
            ],
            "raw_link": ["acme/native"],
            "link": {
                "libs": ["m", "z"],
                "pkgconfig": [{"name": "openssl", "min": "3.0"}],
                "raw": {"ldflags": ["-Wl,--as-needed"]}
            },
            "select": [
                {
                    "when": {"os": "darwin", "arch": ["aarch64", "x86_64"]},
                    "modules": [{"path": "sys/darwin.cinch"}],
                    "link": {"frameworks": ["Security"]}
                }
            ],
            "dependencies": [
                {"name": "acme/bytes", "source": "path", "path": "../bytes"},
                {"name": "reg/util", "version": "^1.0"}
            ],
            "meta_plugins": [
                {"module": "meta/lint", "allow": ["diagnostics", "wrap-observe-pure"]}
            ]
        });
        let toml_text = manifest_to_toml(&original).expect("serialize manifest");
        let reparsed = parse_manifest_json(&toml_text).expect("reparse manifest");
        assert_eq!(reparsed, original);

        let empty_mods = json!({
            "name": "cinch/generated-library",
            "version": "0.1.0",
            "modules": [],
            "link": {"libs": ["c++"]}
        });
        let empty_toml = manifest_to_toml(&empty_mods).expect("serialize empty modules");
        assert_eq!(parse_manifest_json(&empty_toml).unwrap(), empty_mods);
    }

    #[test]
    fn interface_json_rejects_negative_and_float_numbers() {
        let neg = "schema = -1\nname = \"acme/bad\"\nversion = \"0.1.0\"\nmodules = []\n";
        assert!(parse_manifest_interface_json(neg).is_err());

        let flt = "schema = 1.5\nname = \"acme/bad\"\nversion = \"0.1.0\"\nmodules = []\n";
        assert!(parse_manifest_interface_json(flt).is_err());

        let ok = "schema = 2\nname = \"acme/ok\"\nversion = \"0.1.0\"\nmodules = []\n";
        assert!(parse_manifest_interface_json(ok).is_ok());
    }

    #[test]
    fn workspace_manifest_parses_table_top_level_inline_and_deps() {
        let ws = WorkspaceManifest::parse(
            crate::cinch_corpus::source("src_manifest", "workspace_manifest_parses_table_top_level_inline_and_deps"),
        )
        .expect("parse [workspace] form");
        assert_eq!(ws.members, vec!["packages/*", "app"]);
        assert_eq!(ws.exclude, vec!["packages/ignored"]);
        assert_eq!(ws.dependencies.len(), 2);

        let top = WorkspaceManifest::parse(
            crate::cinch_corpus::source("src_manifest", "workspace_manifest_parses_table_top_level_inline_and_deps_2"),
        )
        .expect("parse top-level form");
        assert_eq!(top.members, vec!["a", "b"]);
        assert_eq!(top.exclude, vec!["b"]);
        assert_eq!(top.inline_packages.len(), 1);
        assert_eq!(top.inline_packages[0].0, PathBuf::from("inline"));
        assert_eq!(top.inline_packages[0].1["name"], "acme/inline");

        assert!(WorkspaceManifest::parse("bogus = 1\n").is_err());
        assert!(WorkspaceManifest::parse("[workspace]\nbogus = 1\n").is_err());
        assert!(
            WorkspaceManifest::parse("members = [\"a\"]\n[workspace]\nmembers = [\"b\"]\n")
                .is_err()
        );
    }

    #[test]
    fn workspace_expand_members_and_resolve_deps() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("packages/a")).unwrap();
        std::fs::create_dir_all(root.join("packages/b")).unwrap();
        std::fs::create_dir_all(root.join("packages/not-a-pkg")).unwrap();
        std::fs::create_dir_all(root.join("libs/shared")).unwrap();
        std::fs::write(
            root.join("packages/a/package.toml"),
            "name = \"acme/a\"\nversion = \"0.1.0\"\nmodules = [{ path = \"a.cinch\" }]\n",
        )
        .unwrap();
        std::fs::write(
            root.join("packages/b/package.toml"),
            "name = \"acme/b\"\nversion = \"0.1.0\"\nmodules = [{ path = \"b.cinch\" }]\n",
        )
        .unwrap();

        let ws = WorkspaceManifest::parse(
            crate::cinch_corpus::source("src_manifest", "workspace_expand_members_and_resolve_deps"),
        )
        .unwrap();
        let expanded = ws.expand_members(root).unwrap();
        assert_eq!(expanded, vec![root.join("packages/a")]);

        let mut member = parse_manifest_json(
            crate::cinch_corpus::source("src_manifest", "workspace_expand_members_and_resolve_deps_2"),
        )
        .unwrap();
        ws.resolve_member_dependencies(&root.join("packages/a"), root, &mut member)
            .unwrap();
        assert_eq!(member["dependencies"][0]["source"], "path");
        assert_eq!(member["dependencies"][0]["path"], "../../libs/shared");
    }

    #[test]
    fn spdx_and_license_file_validation() {
        for valid in [
            "MIT",
            "Apache-2.0 WITH LLVM-exception",
            "MIT OR Apache-2.0",
            "(MIT OR Apache-2.0) AND BSD-3-Clause",
            "GPL-3.0-or-later WITH GCC-exception-3.1",
            "GPL-2.0+",
            "LicenseRef-Custom-1.0",
        ] {
            validate_spdx_expression(valid)
                .unwrap_or_else(|e| panic!("expected `{valid}` to be valid SPDX: {e}"));
        }

        for invalid in [
            "",
            "   ",
            "MIT Apache-2.0",
            "MIT / Apache-2.0",
            "MIT OR",
            "AND MIT",
            "(MIT",
            "MIT)",
            "Apache-2.0 WITH",
            "Apache-2.0 WITH OR",
            "-leading-dash",
        ] {
            assert!(
                validate_spdx_expression(invalid).is_err(),
                "expected `{invalid}` to fail SPDX validation"
            );
        }

        assert_eq!(
            validate_license_file_path("LICENSE").unwrap(),
            PathBuf::from("LICENSE")
        );
        assert_eq!(
            validate_license_file_path("legal/LICENSE.txt").unwrap(),
            PathBuf::from("legal/LICENSE.txt")
        );
        for bad in ["", "/etc/passwd", "../LICENSE", "./LICENSE", "a//b", "a\\b"] {
            assert!(
                validate_license_file_path(bad).is_err(),
                "expected `{bad}` to fail license-file validation"
            );
        }

        let pkg = crate::driver::Package::parse(
            "schema = 2\nname = \"acme/demo\"\nversion = \"0.1.0\"\nlicense = \"Apache-2.0 WITH LLVM-exception\"\nlicense-file = \"LICENSE\"\nmodules = [{ path = \"main.cinch\" }]\n",
        )
        .unwrap();
        assert_eq!(pkg.license.as_deref(), Some("Apache-2.0 WITH LLVM-exception"));
        assert_eq!(pkg.license_file, Some(PathBuf::from("LICENSE")));

        assert!(crate::driver::Package::parse(
            "schema = 2\nname = \"acme/bad\"\nversion = \"0.1.0\"\nlicense = \"MIT / Apache-2.0\"\nmodules = [{ path = \"main.cinch\" }]\n",
        )
        .is_err());
        assert!(crate::driver::Package::parse(
            "schema = 2\nname = \"acme/bad\"\nversion = \"0.1.0\"\nlicense-file = \"../LICENSE\"\nmodules = [{ path = \"main.cinch\" }]\n",
        )
        .is_err());
    }
}
