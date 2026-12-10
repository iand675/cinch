//! Resolve transitive non-base stdlib module dependencies from seed/prelude
//! (1:1 port of tooling/stdlib_closure.py).
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::Path;

use crate::toml;

pub fn base_package_modules(root: &Path) -> Result<BTreeSet<String>, String> {
    let manifest_path = root.join("seed/prelude/package.toml");
    let text = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("read {}: {e}", manifest_path.display()))?;
    let doc = toml::parse(&text).map_err(|e| format!("parse {}: {e}", manifest_path.display()))?;
    let mut out = BTreeSet::new();
    if let Some(mods) = doc.get("modules").and_then(|v| v.as_array()) {
        for row in mods {
            if let Some(name) = row.get_str("name").or_else(|| row.get_str("path").map(|p| p.strip_suffix(".cinch").unwrap_or(p))) {
                out.insert(name.to_string());
            }
        }
    }
    out.insert("Prelude.Generated".to_string());
    Ok(out)
}

/// Extract imported module names from a Cinch source file.
/// Matches `^\s*import\s+([A-Z][A-Za-z0-9_]*(?:\.[A-Z][A-Za-z0-9_]*)*)\b`.
pub fn imported_modules(source: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(source);
    let mut found = Vec::new();
    for raw in text.lines() {
        let stripped = raw.trim_start();
        if stripped.starts_with("--") {
            continue;
        }
        let Some(rest) = stripped.strip_prefix("import") else {
            continue;
        };
        let mut chars = rest.chars();
        match chars.next() {
            Some(c) if c.is_whitespace() => {}
            _ => continue,
        }
        let after_ws = rest.trim_start();
        if let Some(module_name) = parse_module_ident(after_ws) {
            found.push(module_name.to_string());
        }
    }
    found
}

fn parse_module_ident(s: &str) -> Option<&str> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_uppercase() {
        return None;
    }
    let mut i = 1;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    while i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_uppercase() {
        i += 2;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            i += 1;
        }
    }
    // Check word boundary (\b)
    if i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        return None;
    }
    Some(&s[..i])
}

pub fn resolve_stdlib_closure(
    root: &Path,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let base = base_package_modules(root)?;
    let prelude = root.join("seed/prelude");
    let mut result = files.clone();
    let mut queue: VecDeque<Vec<u8>> = result.values().cloned().collect();
    let mut seen: BTreeSet<String> = result
        .keys()
        .filter_map(|name| name.strip_suffix(".cinch").map(str::to_string))
        .collect();
    while let Some(src) = queue.pop_front() {
        for module in imported_modules(&src) {
            if base.contains(&module) || seen.contains(&module) {
                continue;
            }
            let rel = format!("{}.cinch", module.replace('.', "/"));
            let candidate = prelude.join(&rel);
            if candidate.is_file() {
                seen.insert(module.clone());
                let data = fs::read(&candidate)
                    .map_err(|e| format!("read {}: {e}", candidate.display()))?;
                result.insert(format!("{module}.cinch"), data.clone());
                queue.push_back(data);
            }
        }
    }
    Ok(result)
}
