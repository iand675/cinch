//! Conflict-free 3-way set merge and additive update for `compiler/pins/*-roots.json`.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::json::{self, Json};

const SET_FIELDS: &[&str] = &["dictionaries", "methods", "units", "modules"];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    SymbolClasses(String, String, String),
    Method(String, i128, String, String),
    Text(String),
    Canonical(String),
}

fn item_sort_key(field: &str, item: &Json) -> SortKey {
    let canonical = item.to_canonical();
    match field {
        "units" | "dictionaries" => {
            if let (Some(sym), Some(cls)) = (item.get_str("symbol"), item.get_str("classes")) {
                return SortKey::SymbolClasses(sym.to_string(), cls.to_string(), canonical);
            }
        }
        "methods" => {
            if let (Some(cls), Some(slot), Some(own)) = (
                item.get_str("class"),
                item.get_i64("slot"),
                item.get_str("own"),
            ) {
                return SortKey::Method(cls.to_string(), slot as i128, own.to_string(), canonical);
            }
        }
        "modules" => {
            if let Some(s) = item.as_str() {
                return SortKey::Text(s.to_string());
            }
        }
        _ => {}
    }
    SortKey::Canonical(canonical)
}

fn collect_array_set(field: &str, val: Option<&Json>) -> Result<BTreeMap<SortKey, Json>, String> {
    let mut map = BTreeMap::new();
    let Some(val) = val else {
        return Ok(map);
    };
    let arr = val
        .as_array()
        .ok_or_else(|| format!("field {field:?} in roots document is not an array"))?;
    for item in arr {
        map.insert(item_sort_key(field, item), item.clone());
    }
    Ok(map)
}

fn collect_set(doc: &Json, field: &str) -> Result<BTreeMap<SortKey, Json>, String> {
    collect_array_set(field, doc.get(field))
}

fn three_way_set(
    b: &BTreeMap<SortKey, Json>,
    o: &BTreeMap<SortKey, Json>,
    t: &BTreeMap<SortKey, Json>,
) -> Vec<Json> {
    // (ours ∪ theirs) \ ((base \ ours) ∪ (base \ theirs))
    let mut merged: BTreeMap<SortKey, Json> = BTreeMap::new();
    for (k, v) in o.iter().chain(t.iter()) {
        let deleted_in_ours = b.contains_key(k) && !o.contains_key(k);
        let deleted_in_theirs = b.contains_key(k) && !t.contains_key(k);
        if !deleted_in_ours && !deleted_in_theirs {
            merged.insert(k.clone(), v.clone());
        }
    }
    merged.into_values().collect()
}

fn is_module_map_field(key: &str, docs: [&Json; 3]) -> bool {
    key == "modules" && docs.iter().any(|d| d.get(key).is_some_and(|v| v.as_object().is_some()))
}

fn collect_module_map(doc: &Json) -> Result<BTreeMap<String, BTreeMap<SortKey, Json>>, String> {
    let mut out = BTreeMap::new();
    let Some(val) = doc.get("modules") else {
        return Ok(out);
    };
    let obj = val
        .as_object()
        .ok_or("field \"modules\" in module-object-roots document is not an object")?;
    for (mod_name, units) in obj {
        out.insert(mod_name.clone(), collect_array_set("units", Some(units))?);
    }
    Ok(out)
}

/// Perform an exact 3-way set merge on canonical `*-roots.json` documents.
///
/// Additions from both `ours` and `theirs` are retained; deletions made on either
/// side relative to `base` are respected unless the other side re-added an item
/// not present in `base`. Conflicting scalar/unknown fields return `Err`.
pub fn merge_roots_json(base: &Json, ours: &Json, theirs: &Json) -> Result<Json, String> {
    let base_obj = base.as_object().ok_or("base roots document is not a JSON object")?;
    let ours_obj = ours.as_object().ok_or("ours roots document is not a JSON object")?;
    let theirs_obj = theirs
        .as_object()
        .ok_or("theirs roots document is not a JSON object")?;

    let mut all_keys: BTreeSet<String> = BTreeSet::new();
    for obj in [base_obj, ours_obj, theirs_obj] {
        for k in obj.keys() {
            all_keys.insert(k.clone());
        }
    }

    let mut out = BTreeMap::new();
    for key in all_keys {
        if is_module_map_field(&key, [base, ours, theirs]) {
            let bm = collect_module_map(base)?;
            let om = collect_module_map(ours)?;
            let tm = collect_module_map(theirs)?;
            let mut mods: BTreeSet<String> = BTreeSet::new();
            for m in [&bm, &om, &tm] {
                for name in m.keys() {
                    mods.insert(name.clone());
                }
            }
            let empty = BTreeMap::new();
            let mut merged_mods = BTreeMap::new();
            for name in mods {
                let items = three_way_set(
                    bm.get(&name).unwrap_or(&empty),
                    om.get(&name).unwrap_or(&empty),
                    tm.get(&name).unwrap_or(&empty),
                );
                if !items.is_empty() {
                    merged_mods.insert(name, Json::Array(items));
                }
            }
            out.insert(key, Json::Object(merged_mods));
        } else if SET_FIELDS.contains(&key.as_str()) {
            let b = collect_set(base, &key)?;
            let o = collect_set(ours, &key)?;
            let t = collect_set(theirs, &key)?;
            out.insert(key, Json::Array(three_way_set(&b, &o, &t)));
        } else {
            let bv = base_obj.get(&key);
            let ov = ours_obj.get(&key);
            let tv = theirs_obj.get(&key);
            let chosen = if ov == tv {
                ov.cloned()
            } else if ov == bv {
                tv.cloned()
            } else if tv == bv {
                ov.cloned()
            } else {
                return Err(format!("conflicting non-set field {key:?} in roots merge"));
            };
            if let Some(val) = chosen {
                out.insert(key, val);
            }
        }
    }
    Ok(Json::Object(out))
}

/// Union `additions` (e.g., `requested-roots.json` or `discovered-roots.json`) into
/// `existing` (`library-object-roots.json` or `module-object-roots.json`).
/// Returns `(merged_doc, added_entries_count)`.
pub fn union_roots_json(existing: &Json, additions: &Json) -> Result<(Json, usize), String> {
    let existing_obj = existing
        .as_object()
        .ok_or("existing roots document is not a JSON object")?;
    let additions_obj = additions
        .as_object()
        .ok_or("additions roots document is not a JSON object")?;

    if let (Some(es), Some(as_)) = (existing.get_i64("schema"), additions.get_i64("schema")) {
        if es != as_ {
            return Err(format!("roots schema mismatch: existing={es}, additions={as_}"));
        }
    }

    let mut out = existing_obj.clone();
    let mut added = 0usize;
    for &field in SET_FIELDS {
        if !existing_obj.contains_key(field) && !additions_obj.contains_key(field) {
            continue;
        }
        if field == "modules"
            && (existing_obj.get(field).is_some_and(|v| v.as_object().is_some())
                || additions_obj.get(field).is_some_and(|v| v.as_object().is_some()))
        {
            let mut merged_mods = collect_module_map(existing)?;
            for (mod_name, add_set) in collect_module_map(additions)? {
                let entry = merged_mods.entry(mod_name).or_default();
                let before = entry.len();
                for (k, v) in add_set {
                    entry.insert(k, v);
                }
                added += entry.len().saturating_sub(before);
            }
            let obj: BTreeMap<String, Json> = merged_mods
                .into_iter()
                .filter(|(_, set)| !set.is_empty())
                .map(|(m, set)| (m, Json::Array(set.into_values().collect())))
                .collect();
            out.insert(field.to_string(), Json::Object(obj));
            continue;
        }
        let mut set = collect_set(existing, field)?;
        let before = set.len();
        for (k, v) in collect_set(additions, field)? {
            set.insert(k, v);
        }
        added += set.len().saturating_sub(before);
        out.insert(field.to_string(), Json::Array(set.into_values().collect()));
    }
    Ok((Json::Object(out), added))
}

fn read_json_strict(path: &Path) -> Result<Json, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    json::parse(&text).map_err(|e| format!("parse {}: {e}", path.display()))
}

fn write_json_atomic(path: &Path, doc: &Json) -> Result<(), String> {
    let tmp = path.with_file_name(format!(
        "{}.{}.tmp",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("roots.json"),
        std::process::id()
    ));
    fs::write(&tmp, format!("{}\n", doc.to_pretty()))
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path)
        .map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), path.display()))?;
    Ok(())
}

/// Git merge driver entry point (`%O %A %B`): merges `base`, `ours`, `theirs` and writes result to `ours`.
pub fn merge_roots_files(base: &Path, ours: &Path, theirs: &Path) -> Result<(), String> {
    let b = read_json_strict(base)?;
    let o = read_json_strict(ours)?;
    let t = read_json_strict(theirs)?;
    let merged = merge_roots_json(&b, &o, &t)?;
    write_json_atomic(ours, &merged)
}

/// Add missing roots from `additions_path` into `target_path` in canonical sorted order.
pub fn add_roots_file(target_path: &Path, additions_path: &Path) -> Result<usize, String> {
    let existing = read_json_strict(target_path)?;
    let additions = read_json_strict(additions_path)?;
    let (merged, added) = union_roots_json(&existing, &additions)?;
    if added > 0 {
        write_json_atomic(target_path, &merged)?;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys;

    fn parse(s: &str) -> Json {
        json::parse(s).unwrap()
    }

    #[test]
    fn merges_concurrent_additions_and_deletions_canonically() {
        let base = parse(
            r#"{
  "schema": 1,
  "dictionaries": [{"classes": "O", "symbol": "Data.List.FromList_List"}],
  "methods": [{"class": "C", "own": "O", "slot": 0}],
  "units": [
    {"classes": "R", "symbol": "A.keep"},
    {"classes": "R", "symbol": "A.drop"}
  ]
}"#,
        );
        let ours = parse(
            r#"{
  "schema": 1,
  "dictionaries": [{"classes": "O", "symbol": "Data.List.FromList_List"}],
  "methods": [
    {"class": "C", "own": "O", "slot": 0},
    {"class": "C", "own": "R", "slot": 1}
  ],
  "units": [
    {"classes": "R", "symbol": "A.keep"},
    {"classes": "O", "symbol": "B.from_ours"}
  ]
}"#,
        );
        let theirs = parse(
            r#"{
  "schema": 1,
  "dictionaries": [
    {"classes": "O", "symbol": "Data.List.FromList_List"},
    {"classes": "R", "symbol": "Data.List.FromList_List"}
  ],
  "methods": [{"class": "C", "own": "O", "slot": 0}],
  "units": [
    {"classes": "R", "symbol": "A.drop"},
    {"classes": "R", "symbol": "A.keep"},
    {"classes": "R", "symbol": "A.from_theirs"}
  ]
}"#,
        );

        let merged = merge_roots_json(&base, &ours, &theirs).unwrap();
        let units: Vec<(&str, &str)> = merged
            .get("units")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|u| (u.get_str("symbol").unwrap(), u.get_str("classes").unwrap()))
            .collect();
        assert_eq!(
            units,
            vec![
                ("A.from_theirs", "R"),
                ("A.keep", "R"),
                ("B.from_ours", "O"),
            ]
        );
        assert_eq!(
            merged.get("dictionaries").unwrap().as_array().unwrap().len(),
            2
        );
        assert_eq!(merged.get("methods").unwrap().as_array().unwrap().len(), 2);
    }

    #[test]
    fn rejects_conflicting_schema_changes() {
        let base = parse(r#"{"schema": 1, "units": []}"#);
        let ours = parse(r#"{"schema": 2, "units": []}"#);
        let theirs = parse(r#"{"schema": 3, "units": []}"#);
        let err = merge_roots_json(&base, &ours, &theirs).unwrap_err();
        assert!(err.contains("conflicting"), "{err}");
    }

    #[test]
    fn round_trips_real_library_and_module_object_roots_byte_identically() {
        let root = sys::find_repo_root();
        for rel in [
            "compiler/pins/library-object-roots.json",
            "compiler/pins/module-object-roots.json",
        ] {
            let path = root.join(rel);
            let raw = fs::read_to_string(&path).unwrap();
            let doc = json::parse(&raw).unwrap();
            let merged = merge_roots_json(&doc, &doc, &doc).unwrap();
            assert_eq!(format!("{}\n", merged.to_pretty()), raw, "{rel}");
        }
    }

    #[test]
    fn merges_module_object_roots_maps_concurrently() {
        let base = parse(r#"{"schema": 1, "modules": {"Cinch.A": [{"classes": "O", "symbol": "Cinch.A.f"}]}}"#);
        let ours = parse(r#"{"schema": 1, "modules": {"Cinch.A": [{"classes": "O", "symbol": "Cinch.A.f"}], "Cinch.B": [{"classes": "R", "symbol": "Cinch.B.g"}]}}"#);
        let theirs = parse(r#"{"schema": 1, "modules": {"Cinch.A": [{"classes": "O", "symbol": "Cinch.A.f"}, {"classes": "R", "symbol": "Cinch.A.h"}]}}"#);
        let merged = merge_roots_json(&base, &ours, &theirs).unwrap();
        let mods = merged.get("modules").unwrap().as_object().unwrap();
        assert_eq!(mods["Cinch.A"].as_array().unwrap().len(), 2);
        assert_eq!(mods["Cinch.B"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn union_roots_adds_only_missing_entries() {
        let existing = parse(
            r#"{"schema": 1, "units": [{"classes": "R", "symbol": "A.one"}], "dictionaries": [], "methods": []}"#,
        );
        let requested = parse(
            r#"{"schema": 1, "units": [{"classes": "R", "symbol": "A.one"}, {"classes": "O", "symbol": "A.two"}], "dictionaries": [], "methods": []}"#,
        );
        let (merged, added) = union_roots_json(&existing, &requested).unwrap();
        assert_eq!(added, 1);
        assert_eq!(merged.get("units").unwrap().as_array().unwrap().len(), 2);
    }
}
