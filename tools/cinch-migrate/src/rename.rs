//! The canonical module rename map and the kebab-case fallback.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Default)]
pub(crate) struct RenameMap {
    /// Draft 0.2 dotted module name -> Draft 0.3 slash path.
    pub(crate) modules: HashMap<String, String>,
    /// repo-relative old source file -> repo-relative new target file.
    pub(crate) files: HashMap<String, String>,
    /// Compound token segments (`MVar` -> `mvar`) from the map.
    pub(crate) overrides: HashMap<String, String>,
}

impl RenameMap {
    pub(crate) fn load(path: &Path) -> Result<RenameMap, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("cannot read rename map {}: {e}", path.display()))?;
        let json: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("cannot parse rename map: {e}"))?;
        let mut map = RenameMap::default();
        if let Some(ov) = json.get("compound_token_overrides").and_then(|v| v.as_object()) {
            for (k, v) in ov {
                if let Some(canon) = v.get("canonical").and_then(|c| c.as_str()) {
                    map.overrides.insert(k.clone(), canon.to_string());
                }
            }
        }
        let entries = json
            .get("entries")
            .and_then(|v| v.as_array())
            .ok_or("rename map has no `entries` array")?;
        for e in entries {
            let (Some(old), Some(new)) = (
                e.get("old_module").and_then(|v| v.as_str()),
                e.get("new_module").and_then(|v| v.as_str()),
            ) else {
                continue;
            };
            map.modules.insert(old.to_string(), new.to_string());
            if let (Some(s), Some(t)) = (
                e.get("source_file").and_then(|v| v.as_str()),
                e.get("target_file").and_then(|v| v.as_str()),
            ) {
                map.files.insert(s.to_string(), t.to_string());
            }
        }
        Ok(map)
    }

    /// The Draft 0.3 path for a Draft 0.2 dotted module name: the map when it
    /// covers the module, else the documented kebab-case algorithm.
    pub(crate) fn module(&self, old: &str) -> String {
        if let Some(new) = self.modules.get(old) {
            return new.clone();
        }
        old.split('.')
            .map(|seg| {
                if let Some(ov) = self.overrides.get(seg) {
                    ov.clone()
                } else {
                    kebab_seg(seg)
                }
            })
            .collect::<Vec<_>>()
            .join("/")
    }
}

/// Lowercase kebab-case for one module path segment: acronyms stay grouped
/// (`Io` -> `io`, `Lsp` -> `lsp`) and numeric suffixes stay attached
/// (`Sha256` -> `sha256`), matching the map's `kebab_case_algorithm`.
pub(crate) fn kebab_seg(seg: &str) -> String {
    let chars: Vec<char> = seg.chars().collect();
    let mut out = String::with_capacity(seg.len() + 4);
    for (i, c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() {
            let boundary = match i.checked_sub(1).map(|p| chars[p]) {
                None => false,
                Some(p) if p.is_ascii_lowercase() || p.is_ascii_digit() => true,
                Some(p) if p.is_ascii_uppercase() => {
                    matches!(chars.get(i + 1), Some(n) if n.is_ascii_lowercase())
                }
                _ => false,
            };
            if boundary {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(*c);
        }
    }
    out
}
