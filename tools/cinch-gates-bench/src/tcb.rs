//! TCB Assumed-prim allowlist verification (`cinch-tcb-allowlist`).

use crate::json::{self, JsonValue};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct AllowlistEntry {
    pub module: Option<String>,
    pub name: Option<String>,
    pub name_prefix: Option<String>,
}

pub fn load_allowlist(path: &Path) -> Result<Vec<AllowlistEntry>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("{e}"))?;
    let data = json::parse(&raw).map_err(|e| format!("{e}"))?;
    let schema = data.get("schema_version").and_then(|v| v.as_i64());
    if schema != Some(1) {
        return Err(format!(
            "unsupported tcb_allowlist schema_version: {:?}",
            data.get("schema_version")
        ));
    }
    let arr = data
        .get("allowed_assumed_prims")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "allowed_assumed_prims must be a list".to_string())?;
    let mut entries = Vec::with_capacity(arr.len());
    for item in arr {
        let module = item
            .get("module")
            .and_then(|v| if v.is_null() { None } else { v.as_str().map(|s| s.to_string()) });
        let name = item.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
        let name_prefix = item
            .get("name_prefix")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        entries.push(AllowlistEntry {
            module,
            name,
            name_prefix,
        });
    }
    Ok(entries)
}

pub fn is_allowed(module: &str, name: &str, allowlist: &[AllowlistEntry]) -> bool {
    for entry in allowlist {
        if let Some(ref em) = entry.module {
            if em != module {
                continue;
            }
        }
        if let Some(ref en) = entry.name {
            if en == name {
                return true;
            }
        } else if let Some(ref ep) = entry.name_prefix {
            if name.starts_with(ep.as_str()) {
                return true;
            }
        }
    }
    false
}

pub fn audit_manifest(
    manifest_path: &Path,
    allowlist: &[AllowlistEntry],
    strict_jpl: bool,
) -> Result<JsonValue, String> {
    let raw = fs::read_to_string(manifest_path).map_err(|e| format!("{e}"))?;
    let doc = json::parse(&raw).map_err(|e| format!("{e}"))?;
    audit_manifest_doc(
        &manifest_path.to_string_lossy(),
        &doc,
        allowlist,
        strict_jpl,
    )
}

pub fn audit_manifest_doc(
    manifest_label: &str,
    doc: &JsonValue,
    allowlist: &[AllowlistEntry],
    strict_jpl: bool,
) -> Result<JsonValue, String> {
    let prims = match doc.get("prims") {
        None => &[][..],
        Some(v) => v
            .as_array()
            .ok_or_else(|| format!("{manifest_label}: expected `prims` array"))?,
    };

    let total_prims = prims.len();
    let mut assumed_allowed: Vec<JsonValue> = Vec::new();
    let mut violations: Vec<JsonValue> = Vec::new();

    for p in prims {
        let mod_name = p.get("module").and_then(|v| v.as_str()).unwrap_or("");
        let name = p.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let tier = p
            .get("tier")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_lowercase();
        let receipt_tiers: Vec<String> = p
            .get("receipts")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|r| {
                        r.as_object()?;
                        Some(
                            r.get("tier")
                                .and_then(|t| t.as_str())
                                .unwrap_or("")
                                .to_lowercase(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();

        let has_assumed = tier == "assumed" || receipt_tiers.iter().any(|t| t == "assumed");

        if has_assumed {
            if is_allowed(mod_name, name, allowlist) {
                assumed_allowed.push(JsonValue::object(vec![
                    ("module", JsonValue::from(mod_name)),
                    ("name", JsonValue::from(name)),
                    ("tier", JsonValue::from(tier.as_str())),
                ]));
            } else {
                violations.push(JsonValue::object(vec![
                    ("manifest", JsonValue::from(manifest_label)),
                    ("module", JsonValue::from(mod_name)),
                    ("name", JsonValue::from(name)),
                    ("tier", JsonValue::from(tier.as_str())),
                    (
                        "receipt_tiers",
                        JsonValue::Array(
                            receipt_tiers
                                .iter()
                                .map(|s| JsonValue::from(s.as_str()))
                                .collect(),
                        ),
                    ),
                    (
                        "reason",
                        JsonValue::from("unallowlisted Assumed prim in build manifest"),
                    ),
                ]));
            }
        } else if strict_jpl {
            let bad_tiers: Vec<&str> = receipt_tiers
                .iter()
                .map(|s| s.as_str())
                .filter(|t| *t != "kernel-proof" && *t != "kernel-cert")
                .collect();
            if !bad_tiers.is_empty() {
                let bad_repr = format!(
                    "[{}]",
                    bad_tiers
                        .iter()
                        .map(|t| format!("'{t}'"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                violations.push(JsonValue::object(vec![
                    ("manifest", JsonValue::from(manifest_label)),
                    ("module", JsonValue::from(mod_name)),
                    ("name", JsonValue::from(name)),
                    ("tier", JsonValue::from(tier.as_str())),
                    (
                        "receipt_tiers",
                        JsonValue::Array(
                            receipt_tiers
                                .iter()
                                .map(|s| JsonValue::from(s.as_str()))
                                .collect(),
                        ),
                    ),
                    (
                        "reason",
                        JsonValue::from(format!(
                            "non-kernel receipt tier(s) under --strict-jpl: {bad_repr}"
                        )),
                    ),
                ]));
            }
        }
    }

    let entry = doc.get("entry").and_then(|v| v.as_str()).unwrap_or("");
    let passed = violations.is_empty();
    Ok(JsonValue::object(vec![
        ("manifest", JsonValue::from(manifest_label)),
        ("entry", JsonValue::from(entry)),
        ("total_prims", JsonValue::from(total_prims)),
        ("assumed_allowed", JsonValue::Array(assumed_allowed)),
        ("violations", JsonValue::Array(violations)),
        ("passed", JsonValue::Bool(passed)),
    ]))
}

pub fn audit_manifests(
    manifests: &[&Path],
    allowlist_path: &Path,
    strict_jpl: bool,
) -> Result<(bool, JsonValue), (i32, String)> {
    let allowlist = load_allowlist(allowlist_path).map_err(|e| {
        (
            2,
            format!(
                "check_tcb_allowlist: failed loading allowlist {}: {e}",
                allowlist_path.display()
            ),
        )
    })?;
    let mut reports = Vec::with_capacity(manifests.len());
    let mut all_passed = true;
    for mp in manifests {
        let rep = audit_manifest(mp, &allowlist, strict_jpl).map_err(|e| {
            (
                2,
                format!("check_tcb_allowlist: failed reading {}: {e}", mp.display()),
            )
        })?;
        if !rep.get("passed").and_then(|v| v.as_bool()).unwrap_or(false) {
            all_passed = false;
        }
        reports.push(rep);
    }
    let payload = JsonValue::object(vec![
        ("passed", JsonValue::Bool(all_passed)),
        ("reports", JsonValue::Array(reports)),
    ]);
    Ok((all_passed, payload))
}

pub fn print_human_reports(payload: &JsonValue) {
    let Some(reports) = payload.get("reports").and_then(|v| v.as_array()) else {
        return;
    };
    for rep in reports {
        let passed = rep.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
        let status = if passed { "PASS" } else { "FAIL" };
        let manifest = rep.get("manifest").and_then(|v| v.as_str()).unwrap_or("");
        let total = rep.get("total_prims").and_then(|v| v.as_u64()).unwrap_or(0);
        let allowed = rep
            .get("assumed_allowed")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        let violations = rep
            .get("violations")
            .and_then(|v| v.as_array())
            .unwrap_or(&[]);
        println!(
            "[{status}] {manifest}: prims={total} allowed_assumed={allowed} violations={}",
            violations.len()
        );
        for v in violations {
            let m = v.get("module").and_then(|x| x.as_str()).unwrap_or("");
            let n = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let t = v.get("tier").and_then(|x| x.as_str()).unwrap_or("");
            let r = v.get("reason").and_then(|x| x.as_str()).unwrap_or("");
            let rts: Vec<String> = v
                .get("receipt_tiers")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.as_str().map(|q| format!("'{q}'")))
                        .collect()
                })
                .unwrap_or_default();
            println!(
                "  [TCB-VIOLATION] {m}.{n} (tier={t}, receipts=[{}]): {r}",
                rts.join(", ")
            );
        }
    }
}
