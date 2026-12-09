//! CLI subcommand `cinch hotpatch` (and alias `cinch upgrade`) for inspecting,
//! verifying, bundling, watching, and rolling back live-patchable Cinch modules.
//!
//! Commands:
//!   cinch hotpatch inspect <file.cinch> [--json]
//!   cinch hotpatch verify <old.cinch> <new.cinch> [--json]
//!   cinch hotpatch bundle <file.cinch> --out-dir <dir> [--from <old.cinch>]
//!       [--state-repr <N>] [--from-repr <N>] [--migrate-symbol <sym>]
//!       [--rollback-symbol <sym>] [--strategy <drain|coexist|checkpoint>]
//!       [--opt-level <0..3>] [--native-object <path>] [--json]
//!   cinch hotpatch watch <file.cinch> --out-dir <dir> [--interval-ms <N>]
//!       [--state-repr <N>] [--strategy <drain|coexist|checkpoint>]
//!       [--opt-level <0..3>] [--native-object <path>]
//!   cinch hotpatch rollback <manifest.hotpatch.json> [--json]

use crate::driver::{self, DriverOptions, Mode};
use crate::interface::{self, HotpatchEntry, Iface, UpgradeEvidence};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const HOTPATCH_USAGE: &str = "\
usage:
  cinch hotpatch inspect <file.cinch> [--json]
      typecheck <file.cinch> and report registered #[hotpatch] slots, state schemas,
      upgrade/rollback declarations, foreign C exports, and ABI layouts
  cinch hotpatch verify <old.cinch> <new.cinch> [--json]
      check cross-revision hotpatch compatibility (layout changes, state_repr jumps,
      slot preservation, migration/rollback authorization, dependent staleness)
  cinch hotpatch bundle <file.cinch> --out-dir <dir> [options]
      compile a versioned shared library (.so/.dylib) and atomically publish
      <dir>/<Module>.hotpatch.json for live reload via effect/evolution
  cinch hotpatch watch <file.cinch> --out-dir <dir> [options] [--interval-ms <N>]
      watch <file.cinch> and re-bundle + atomically swap the manifest on save
  cinch hotpatch rollback <manifest.hotpatch.json> [--json]
      atomically roll back an active manifest to the prior authorized revision

bundle/watch options:
  --out-dir <dir>          output directory for bundles and .hotpatch.json (required)
  --from <old.cinch>       verify compatibility against <old.cinch> before bundling
  --state-repr <N>         explicit state representation id (overrides #[hotpatch(state = N)])
  --from-repr <N>          source state representation id when migrating live state
  --migrate-symbol <sym>   C export symbol for forward migration (inferred if exported)
  --rollback-symbol <sym>  C export symbol for reverse rollback (inferred if exported)
  --strategy <mode>        drain | coexist | checkpoint (overrides module/upgrade attribute)
  --opt-level <0|1|2|3>    clang optimization level (default 0)
  --native-object <path>   extra native object/archive to link (repeatable)
  --interval-ms <N>        watch poll interval in milliseconds (default 250)
  --json                   emit structured JSON output
";

pub fn cli(args: &[String]) -> i32 {
    match args.first().map(|s| s.as_str()) {
        None | Some("-h") | Some("--help") | Some("help") => {
            print!("{HOTPATCH_USAGE}");
            0
        }
        Some("inspect") => cli_inspect(&args[1..]),
        Some("verify") => cli_verify(&args[1..]),
        Some("bundle") => cli_bundle(&args[1..]),
        Some("watch") => cli_watch(&args[1..]),
        Some("rollback") => cli_rollback(&args[1..]),
        Some(other) => {
            eprintln!("cinch hotpatch: unknown subcommand `{other}`\n{HOTPATCH_USAGE}");
            2
        }
    }
}

/// Check `entry` with the full package-aware driver and return the checked
/// entry module's `Iface` (plus all interfaces in its closure).
fn check_and_load_entry_iface(entry: &Path) -> crate::Result<(Iface, Vec<Iface>)> {
    let opts = DriverOptions::default();
    driver::driver_opts(Mode::Check, entry, None, &opts)?;
    let stem = entry
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| crate::Error::plain(format!("{}: invalid entry path", entry.display())))?;
    let build_dir = entry
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("build");
    let cpk = build_dir.join(format!("{stem}.cpk"));
    let loaded = interface::read_package(&cpk)?;
    let ifaces: Vec<Iface> = loaded.into_iter().map(|(i, _)| i).collect();
    // Locate the module declared by `entry` itself (fallback: last user module).
    let declared_mod = parse_module_header_name(entry);
    let entry_iface = declared_mod
        .as_deref()
        .and_then(|name| ifaces.iter().find(|i| i.module == name))
        .or_else(|| ifaces.last())
        .cloned()
        .ok_or_else(|| {
            crate::Error::plain(format!(
                "{}: no compiled interface found in {}",
                entry.display(),
                cpk.display()
            ))
        })?;
    Ok((entry_iface, ifaces))
}

fn parse_module_header_name(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("module ") {
            let name = rest.split_whitespace().next()?;
            return Some(name.to_string());
        }
    }
    None
}

fn foreign_export_c_symbol(iface: &Iface, cinch_local_name: &str) -> Option<String> {
    iface
        .exports
        .foreign
        .iter()
        .find(|f| {
            f.kind == "export"
                && (f.symbol == cinch_local_name
                    || f.symbol.ends_with(&format!(".{cinch_local_name}")))
        })
        .map(|f| f.external.clone())
}

fn all_foreign_exports(iface: &Iface) -> Vec<(String, String, String)> {
    iface
        .exports
        .foreign
        .iter()
        .filter(|f| f.kind == "export")
        .map(|f| (f.symbol.clone(), f.external.clone(), f.ty.clone()))
        .collect()
}

fn inferred_strategy(iface: &Iface) -> String {
    let hotpatch = iface.hotpatch_entries();
    let upgrades = iface.upgrade_evidences();
    if let Some(m) = hotpatch.iter().find(|h| h.kind == "module") {
        if let Some(s) = &m.strategy {
            return s.clone();
        }
    }
    if let Some(u) = upgrades.iter().rev().find(|u| u.strategy.is_some()) {
        if let Some(s) = &u.strategy {
            return s.clone();
        }
    }
    if upgrades.iter().any(|u| u.migrated) {
        "drain".to_string()
    } else {
        "drain".to_string()
    }
}

fn inferred_state_repr(iface: &Iface) -> u64 {
    let hotpatch = iface.hotpatch_entries();
    // Prefer the highest explicit `#[hotpatch(state = N)]` on a record, then module header.
    if let Some(max_state) = hotpatch
        .iter()
        .filter(|h| h.kind == "state")
        .filter_map(|h| h.state_repr)
        .max()
    {
        return max_state;
    }
    if let Some(m) = hotpatch.iter().find(|h| h.kind == "module") {
        if let Some(s) = m.state_repr {
            return s;
        }
    }
    1
}

fn inferred_version(iface: &Iface) -> Option<u64> {
    iface
        .hotpatch_entries()
        .into_iter()
        .find(|h| h.kind == "module")
        .and_then(|h| h.version)
}

fn upgrade_to_json(u: &UpgradeEvidence) -> serde_json::Value {
    serde_json::json!({
        "old": u.old,
        "new": u.new,
        "migrated": u.migrated,
        "rollback": u.rollback,
        "strategy": u.strategy,
        "migrate_symbol": u.migrate_symbol,
        "rollback_symbol": u.rollback_symbol,
        "added": u.added.iter().map(|(n, t)| serde_json::json!({"name": n, "type": t})).collect::<Vec<_>>(),
        "retyped": u.retyped,
        "removed": u.removed,
    })
}

fn hotpatch_entry_to_json(h: &HotpatchEntry, iface: &Iface) -> serde_json::Value {
    let c_symbol = if h.kind == "fn" {
        foreign_export_c_symbol(iface, &h.name)
    } else {
        None
    };
    serde_json::json!({
        "kind": h.kind,
        "name": h.name,
        "slot": h.slot,
        "c_symbol": c_symbol,
        "strategy": h.strategy,
        "state_repr": h.state_repr,
        "version": h.version,
    })
}

// ------------------------------------------------------------------ inspect

fn cli_inspect(args: &[String]) -> i32 {
    let mut file: Option<&str> = None;
    let mut as_json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => as_json = true,
            "-h" | "--help" => {
                print!("{HOTPATCH_USAGE}");
                return 0;
            }
            other if other.starts_with('-') => {
                eprintln!("cinch hotpatch inspect: unknown flag `{other}`");
                return 2;
            }
            other => {
                if file.is_some() {
                    eprintln!("cinch hotpatch inspect: expected one source file");
                    return 2;
                }
                file = Some(other);
            }
        }
    }
    let Some(file) = file else {
        eprintln!("cinch hotpatch inspect: missing <file.cinch>");
        return 2;
    };
    let (iface, _) = match check_and_load_entry_iface(Path::new(file)) {
        Ok(res) => res,
        Err(e) => {
            eprintln!("cinch hotpatch inspect: {e}");
            return 1;
        }
    };
    let hash = iface.iface_hash();
    let exports = all_foreign_exports(&iface);
    let strategy = inferred_strategy(&iface);
    let state_repr = inferred_state_repr(&iface);

    let hotpatch = iface.hotpatch_entries();
    let upgrades = iface.upgrade_evidences();

    if as_json {
        let doc = serde_json::json!({
            "module": iface.module,
            "iface_hash": hash,
            "hotpatch_registered": !hotpatch.is_empty() || !upgrades.is_empty(),
            "default_strategy": strategy,
            "state_repr": state_repr,
            "hotpatch": hotpatch.iter().map(|h| hotpatch_entry_to_json(h, &iface)).collect::<Vec<_>>(),
            "upgrades": upgrades.iter().map(upgrade_to_json).collect::<Vec<_>>(),
            "foreign_exports": exports.iter().map(|(n, sym, ty)| serde_json::json!({
                "name": n,
                "symbol": sym,
                "scheme": ty,
            })).collect::<Vec<_>>(),
            "layouts": iface.layouts.iter().map(|l| serde_json::json!({
                "name": l.name,
                "repr": l.repr,
                "size": l.size,
                "align": l.align,
            })).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&doc).unwrap());
        return 0;
    }

    println!("module: {}", iface.module);
    println!("iface_hash: {hash}");
    println!("default_strategy: {strategy}");
    println!("state_repr: {state_repr}");
    if hotpatch.is_empty() {
        println!("hotpatch registrations: (none — annotate module, records, or functions with #[hotpatch])");
    } else {
        println!("hotpatch registrations ({}):", hotpatch.len());
        for h in &hotpatch {
            let mut details = Vec::new();
            if h.slot != h.name {
                details.push(format!("slot={}", h.slot));
            }
            if let Some(s) = &h.strategy {
                details.push(format!("strategy={s}"));
            }
            if let Some(r) = h.state_repr {
                details.push(format!("state={r}"));
            }
            if let Some(v) = h.version {
                details.push(format!("version={v}"));
            }
            if h.kind == "fn" {
                if let Some(csym) = foreign_export_c_symbol(&iface, &h.name) {
                    details.push(format!("c_export={csym}"));
                }
            }
            let suffix = if details.is_empty() {
                String::new()
            } else {
                format!(" ({})", details.join(", "))
            };
            println!("  - [{}] {}{}", h.kind, h.name, suffix);
        }
    }
    if upgrades.is_empty() {
        println!("upgrades: (none)");
    } else {
        println!("upgrades ({}):", upgrades.len());
        for u in &upgrades {
            let mode = if u.migrated { "migrated" } else { "record-view" };
            let rb = if u.rollback { "rollback=authorized" } else { "rollback=none" };
            let strat = u.strategy.as_deref().unwrap_or(&strategy);
            println!(
                "  - {} -> {} [{mode}, {rb}, strategy={strat}, added={}, retyped={}, removed={}]",
                u.old,
                u.new,
                u.added.len(),
                u.retyped.len(),
                u.removed.len()
            );
            if let Some(ms) = &u.migrate_symbol {
                let csym = foreign_export_c_symbol(&iface, ms)
                    .map(|c| format!(" (c_export={c})"))
                    .unwrap_or_default();
                println!("      migrate: {ms}{csym}");
            }
            if let Some(rs) = &u.rollback_symbol {
                let csym = foreign_export_c_symbol(&iface, rs)
                    .map(|c| format!(" (c_export={c})"))
                    .unwrap_or_default();
                println!("      rollback: {rs}{csym}");
            }
        }
    }
    if !exports.is_empty() {
        println!("foreign C exports ({}):", exports.len());
        for (name, sym, scheme) in &exports {
            println!("  - {sym} <- {name} :: {scheme}");
        }
    }
    0
}

// ------------------------------------------------------------------ verify

#[derive(Debug)]
struct VerifyFinding {
    severity: &'static str, // "error" | "warn" | "info"
    dimension: &'static str,
    message: String,
}

struct VerifyReport {
    compatible: bool,
    old_module: String,
    new_module: String,
    old_hash: String,
    new_hash: String,
    old_state_repr: u64,
    new_state_repr: u64,
    requires_migration: bool,
    migration_verified: bool,
    rollback_authorized: bool,
    dependents_stale: bool,
    findings: Vec<VerifyFinding>,
}

fn verify_revisions(old_iface: &Iface, new_iface: &Iface) -> VerifyReport {
    let mut findings = Vec::new();
    let old_hash = old_iface.iface_hash();
    let new_hash = new_iface.iface_hash();
    let old_state_repr = inferred_state_repr(old_iface);
    let new_state_repr = inferred_state_repr(new_iface);
    let dependents_stale = old_hash != new_hash;

    if old_iface.module != new_iface.module {
        findings.push(VerifyFinding {
            severity: "warn",
            dimension: "module-identity",
            message: format!(
                "module name changed from `{}` to `{}`",
                old_iface.module, new_iface.module
            ),
        });
    }

    // 1. Check that all old #[hotpatch] function slots remain present in new.
    let old_hotpatch = old_iface.hotpatch_entries();
    let new_hotpatch = new_iface.hotpatch_entries();
    let new_upgrades = new_iface.upgrade_evidences();
    let new_fn_slots: BTreeSet<&str> = new_hotpatch
        .iter()
        .filter(|h| h.kind == "fn")
        .map(|h| h.slot.as_str())
        .collect();
    let new_foreign_syms: BTreeMap<&str, &str> = new_iface
        .exports
        .foreign
        .iter()
        .filter(|f| f.kind == "export")
        .map(|f| (f.external.as_str(), f.ty.as_str()))
        .collect();

    for h in old_hotpatch.iter().filter(|h| h.kind == "fn") {
        if !new_fn_slots.contains(h.slot.as_str()) {
            findings.push(VerifyFinding {
                severity: "error",
                dimension: "removed-hotpatch-slot",
                message: format!(
                    "hotpatch entry point `{}` (slot `{}`) present in old revision is missing from new revision",
                    h.name, h.slot
                ),
            });
        }
    }

    // Check foreign C export ABI stability (signatures of preserved C exports).
    for old_f in old_iface.exports.foreign.iter().filter(|f| f.kind == "export") {
        if let Some(new_ty) = new_foreign_syms.get(old_f.external.as_str()) {
            if *new_ty != old_f.ty.as_str() {
                findings.push(VerifyFinding {
                    severity: "error",
                    dimension: "abi-signature-change",
                    message: format!(
                        "foreign export `{}` changed signature from `{}` to `{}`",
                        old_f.external, old_f.ty, new_ty
                    ),
                });
            }
        }
    }

    // 2. Check ABI layout changes (spec §2 Representation / D86).
    let old_layouts: BTreeMap<&str, &interface::AbiLayout> = old_iface
        .layouts
        .iter()
        .map(|l| (l.name.as_str(), l))
        .collect();
    let mut layout_changed_types = Vec::new();
    for nl in &new_iface.layouts {
        if let Some(ol) = old_layouts.get(nl.name.as_str()) {
            if *ol != nl {
                layout_changed_types.push(nl.name.clone());
            }
        }
    }

    // 3. Check state_repr evolution & checked `upgrade` coverage.
    let requires_migration = old_state_repr != new_state_repr || !layout_changed_types.is_empty();
    let checked_upgrade = new_upgrades.iter().find(|u| u.migrated);
    let compatible_view = new_upgrades.iter().find(|u| !u.migrated);

    let migration_verified;
    let rollback_authorized;
    if requires_migration {
        if let Some(u) = checked_upgrade {
            migration_verified = true;
            rollback_authorized = u.rollback;
            findings.push(VerifyFinding {
                severity: "info",
                dimension: "state-migration",
                message: format!(
                    "state transition repr {} -> {} covered by checked linear upgrade `{} -> {}` (rollback={})",
                    old_state_repr, new_state_repr, u.old, u.new, u.rollback
                ),
            });
        } else if old_state_repr == new_state_repr && compatible_view.is_some() {
            migration_verified = true;
            rollback_authorized = true;
        } else {
            migration_verified = false;
            rollback_authorized = false;
            if old_state_repr != new_state_repr {
                findings.push(VerifyFinding {
                    severity: "error",
                    dimension: "missing-state-migration",
                    message: format!(
                        "state representation changed ({old_state_repr} -> {new_state_repr}), but new revision declares no checked `upgrade ... where migrate = ...` declaration"
                    ),
                });
            }
            for ty in &layout_changed_types {
                findings.push(VerifyFinding {
                    severity: "error",
                    dimension: "representation-change",
                    message: format!(
                        "ABI layout of `{ty}` changed without a checked migration in the new revision (spec §2 / D86)"
                    ),
                });
            }
        }
    } else {
        migration_verified = true;
        rollback_authorized = true;
        findings.push(VerifyFinding {
            severity: "info",
            dimension: "state-compatibility",
            message: format!(
                "state representation unchanged (repr {old_state_repr}); code-only hotpatch is directly activatable and rollback-safe"
            ),
        });
    }

    if dependents_stale {
        findings.push(VerifyFinding {
            severity: "info",
            dimension: "dependent-update-set",
            message: format!(
                "interface hash changed ({old_hash} -> {new_hash}); specialized callers must be included in the update set (spec §8)"
            ),
        });
    }

    let compatible = !findings.iter().any(|f| f.severity == "error");
    VerifyReport {
        compatible,
        old_module: old_iface.module.clone(),
        new_module: new_iface.module.clone(),
        old_hash,
        new_hash,
        old_state_repr,
        new_state_repr,
        requires_migration,
        migration_verified,
        rollback_authorized,
        dependents_stale,
        findings,
    }
}

fn cli_verify(args: &[String]) -> i32 {
    let mut files: Vec<&str> = Vec::new();
    let mut as_json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => as_json = true,
            "-h" | "--help" => {
                print!("{HOTPATCH_USAGE}");
                return 0;
            }
            other if other.starts_with('-') => {
                eprintln!("cinch hotpatch verify: unknown flag `{other}`");
                return 2;
            }
            other => files.push(other),
        }
    }
    if files.len() != 2 {
        eprintln!("cinch hotpatch verify: expected <old.cinch> <new.cinch>");
        return 2;
    }
    let (old_iface, _) = match check_and_load_entry_iface(Path::new(files[0])) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("cinch hotpatch verify (old): {e}");
            return 1;
        }
    };
    let (new_iface, _) = match check_and_load_entry_iface(Path::new(files[1])) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("cinch hotpatch verify (new): {e}");
            return 1;
        }
    };
    let report = verify_revisions(&old_iface, &new_iface);
    if as_json {
        let doc = serde_json::json!({
            "compatible": report.compatible,
            "old_module": report.old_module,
            "new_module": report.new_module,
            "old_iface_hash": report.old_hash,
            "new_iface_hash": report.new_hash,
            "old_state_repr": report.old_state_repr,
            "new_state_repr": report.new_state_repr,
            "requires_migration": report.requires_migration,
            "migration_verified": report.migration_verified,
            "rollback_authorized": report.rollback_authorized,
            "dependents_stale": report.dependents_stale,
            "findings": report.findings.iter().map(|f| serde_json::json!({
                "severity": f.severity,
                "dimension": f.dimension,
                "message": f.message,
            })).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&doc).unwrap());
    } else {
        println!(
            "hotpatch verify: {} ({} -> {})",
            if report.compatible { "COMPATIBLE" } else { "BLOCKED" },
            files[0],
            files[1]
        );
        println!(
            "  state_repr: {} -> {} (migration_required={}, migration_verified={}, rollback_authorized={})",
            report.old_state_repr,
            report.new_state_repr,
            report.requires_migration,
            report.migration_verified,
            report.rollback_authorized
        );
        println!(
            "  iface_hash: {} -> {} (dependents_stale={})",
            report.old_hash, report.new_hash, report.dependents_stale
        );
        for f in &report.findings {
            println!("  [{}] ({}) {}", f.severity, f.dimension, f.message);
        }
    }
    if report.compatible { 0 } else { 1 }
}

// ------------------------------------------------------------------ bundle

struct BundleArgs {
    file: PathBuf,
    out_dir: PathBuf,
    from: Option<PathBuf>,
    state_repr: Option<u64>,
    from_repr: Option<u64>,
    migrate_symbol: Option<String>,
    rollback_symbol: Option<String>,
    strategy: Option<String>,
    opt_level: Option<u8>,
    native_objects: Vec<PathBuf>,
    interval_ms: u64,
    as_json: bool,
}

fn parse_bundle_args(sub: &str, args: &[String]) -> Result<BundleArgs, i32> {
    let mut file: Option<PathBuf> = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut from: Option<PathBuf> = None;
    let mut state_repr: Option<u64> = None;
    let mut from_repr: Option<u64> = None;
    let mut migrate_symbol: Option<String> = None;
    let mut rollback_symbol: Option<String> = None;
    let mut strategy: Option<String> = None;
    let mut opt_level: Option<u8> = None;
    let mut native_objects: Vec<PathBuf> = Vec::new();
    let mut interval_ms: u64 = 250;
    let mut as_json = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print!("{HOTPATCH_USAGE}");
                return Err(0);
            }
            "--json" => as_json = true,
            "--out-dir" => {
                i += 1;
                out_dir = Some(PathBuf::from(args.get(i).ok_or_else(|| {
                    eprintln!("cinch hotpatch {sub}: --out-dir requires a directory");
                    2
                })?));
            }
            "--from" => {
                i += 1;
                from = Some(PathBuf::from(args.get(i).ok_or_else(|| {
                    eprintln!("cinch hotpatch {sub}: --from requires a source file");
                    2
                })?));
            }
            "--state-repr" => {
                i += 1;
                let v = args.get(i).ok_or(2)?.parse::<u64>().map_err(|_| {
                    eprintln!("cinch hotpatch {sub}: --state-repr expects a non-negative integer");
                    2
                })?;
                state_repr = Some(v);
            }
            "--from-repr" => {
                i += 1;
                let v = args.get(i).ok_or(2)?.parse::<u64>().map_err(|_| {
                    eprintln!("cinch hotpatch {sub}: --from-repr expects a non-negative integer");
                    2
                })?;
                from_repr = Some(v);
            }
            "--migrate-symbol" => {
                i += 1;
                migrate_symbol = Some(args.get(i).ok_or(2)?.clone());
            }
            "--rollback-symbol" => {
                i += 1;
                rollback_symbol = Some(args.get(i).ok_or(2)?.clone());
            }
            "--strategy" => {
                i += 1;
                let s = args.get(i).ok_or(2)?.clone();
                if !matches!(s.as_str(), "drain" | "coexist" | "checkpoint") {
                    eprintln!(
                        "cinch hotpatch {sub}: unknown strategy `{s}` (expected drain, coexist, or checkpoint)"
                    );
                    return Err(2);
                }
                strategy = Some(s);
            }
            "--opt-level" => {
                i += 1;
                let lvl = args.get(i).ok_or(2)?.parse::<u8>().map_err(|_| 2)?;
                if lvl > 3 {
                    eprintln!("cinch hotpatch {sub}: --opt-level must be 0..=3");
                    return Err(2);
                }
                opt_level = Some(lvl);
            }
            "--native-object" => {
                i += 1;
                native_objects.push(PathBuf::from(args.get(i).ok_or(2)?));
            }
            "--interval-ms" => {
                i += 1;
                interval_ms = args.get(i).ok_or(2)?.parse::<u64>().map_err(|_| 2)?;
            }
            other if other.starts_with('-') => {
                eprintln!("cinch hotpatch {sub}: unknown flag `{other}`");
                return Err(2);
            }
            other => {
                if file.is_some() {
                    eprintln!("cinch hotpatch {sub}: expected one source file");
                    return Err(2);
                }
                file = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }

    let Some(file) = file else {
        eprintln!("cinch hotpatch {sub}: missing <file.cinch>");
        return Err(2);
    };
    let Some(out_dir) = out_dir else {
        eprintln!("cinch hotpatch {sub}: missing --out-dir <dir>");
        return Err(2);
    };
    Ok(BundleArgs {
        file,
        out_dir,
        from,
        state_repr,
        from_repr,
        migrate_symbol,
        rollback_symbol,
        strategy,
        opt_level,
        native_objects,
        interval_ms,
        as_json,
    })
}

fn shared_lib_ext() -> &'static str {
    if cfg!(target_os = "macos") {
        "dylib"
    } else if cfg!(target_os = "windows") {
        "dll"
    } else {
        "so"
    }
}

fn sha256_file_hex(path: &Path) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    let mut h = Sha256::new();
    h.update(&bytes);
    let digest = h.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

fn atomic_write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn build_one_bundle(cfg: &BundleArgs) -> crate::Result<serde_json::Value> {
    // 1. Check the new source and load its interface.
    let (new_iface, _) = check_and_load_entry_iface(&cfg.file)?;

    // 2. Optional compatibility verification against `--from`.
    if let Some(old_path) = &cfg.from {
        let (old_iface, _) = check_and_load_entry_iface(old_path)?;
        let report = verify_revisions(&old_iface, &new_iface);
        if !report.compatible {
            let errs: Vec<String> = report
                .findings
                .iter()
                .filter(|f| f.severity == "error")
                .map(|f| format!("({}) {}", f.dimension, f.message))
                .collect();
            return Err(crate::Error::plain(format!(
                "hotpatch compatibility verification failed: {}",
                errs.join("; ")
            )));
        }
    }

    fs::create_dir_all(&cfg.out_dir)
        .map_err(|e| crate::Error::plain(format!("{}: {e}", cfg.out_dir.display())))?;

    let mod_name = new_iface.module.clone();
    let manifest_path = cfg.out_dir.join(format!("{mod_name}.hotpatch.json"));
    let history_path = cfg.out_dir.join(format!("{mod_name}.hotpatch.history.json"));

    // Read existing epoch & state_repr from prior manifest if present.
    let prev_manifest: Option<serde_json::Value> = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let next_epoch = prev_manifest
        .as_ref()
        .and_then(|v| v.get("epoch").and_then(|e| e.as_u64()))
        .unwrap_or(0)
        + 1;
    let prev_repr = prev_manifest
        .as_ref()
        .and_then(|v| v.get("state_repr").and_then(|r| r.as_u64()));

    // 3. Compile shared library into a temporary file, hash it, then move to
    //    a unique content-addressed filename so `dlopen_local` always loads
    //    the fresh revision cleanly without path-cache aliasing.
    let ext = shared_lib_ext();
    let stage_so = cfg
        .out_dir
        .join(format!("{mod_name}.v{next_epoch}.staging.{ext}"));
    let mut build_opts = DriverOptions::default();
    build_opts.shared = true;
    build_opts.opt_level = cfg.opt_level;
    build_opts.native_objects = cfg.native_objects.clone();
    driver::driver_opts(Mode::Build, &cfg.file, Some(&stage_so), &build_opts)?;

    let sha256 = sha256_file_hex(&stage_so)
        .map_err(|e| crate::Error::plain(format!("sha256 {}: {e}", stage_so.display())))?;
    let short_hash = &sha256[..12];
    let bundle_filename = format!("{mod_name}.v{next_epoch}.{short_hash}.{ext}");
    let final_so = cfg.out_dir.join(&bundle_filename);
    fs::rename(&stage_so, &final_so)
        .map_err(|e| crate::Error::plain(format!("rename {}: {e}", final_so.display())))?;
    // Clean up companion staging `.ll` if present.
    let stage_ll = stage_so.with_extension("ll");
    if stage_ll.exists() {
        let _ = fs::remove_file(&stage_ll);
    }

    let state_repr = cfg
        .state_repr
        .unwrap_or_else(|| inferred_state_repr(&new_iface));
    let from_repr = cfg.from_repr.or(prev_repr).unwrap_or(state_repr);
    let strategy = cfg
        .strategy
        .clone()
        .unwrap_or_else(|| inferred_strategy(&new_iface));
    let version_num = inferred_version(&new_iface).unwrap_or(next_epoch);

    let new_hotpatch = new_iface.hotpatch_entries();
    let new_upgrades = new_iface.upgrade_evidences();
    // Resolve migrate / rollback C export symbols from explicit flags or checked `upgrade` evidence.
    let latest_upgrade = new_upgrades.iter().rev().find(|u| u.migrated);
    let migrate_symbol = cfg
        .migrate_symbol
        .clone()
        .or_else(|| {
            latest_upgrade
                .and_then(|u| u.migrate_symbol.as_deref())
                .and_then(|name| foreign_export_c_symbol(&new_iface, name))
        })
        .or_else(|| foreign_export_c_symbol(&new_iface, "migrate"))
        .unwrap_or_default();

    let rollback_symbol = cfg
        .rollback_symbol
        .clone()
        .or_else(|| {
            latest_upgrade
                .and_then(|u| u.rollback_symbol.as_deref())
                .and_then(|name| foreign_export_c_symbol(&new_iface, name))
        })
        .or_else(|| foreign_export_c_symbol(&new_iface, "rollback"))
        .unwrap_or_default();

    let rollback_authorized =
        from_repr == state_repr || !rollback_symbol.is_empty() || latest_upgrade.is_some_and(|u| u.rollback);

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let manifest = serde_json::json!({
        "schema": 1,
        "module": mod_name,
        "epoch": next_epoch,
        "version": version_num,
        "bundle_path": bundle_filename,
        "sha256": sha256,
        "iface_hash": new_iface.iface_hash(),
        "state_repr": state_repr,
        "from_repr": from_repr,
        "strategy": strategy,
        "migrate_symbol": migrate_symbol,
        "rollback_symbol": rollback_symbol,
        "rollback_authorized": rollback_authorized,
        "required_features": [],
        "hotpatch": new_hotpatch.iter().map(|h| hotpatch_entry_to_json(h, &new_iface)).collect::<Vec<_>>(),
        "upgrades": new_upgrades.iter().map(upgrade_to_json).collect::<Vec<_>>(),
        "foreign_exports": all_foreign_exports(&new_iface).into_iter().map(|(n, sym, ty)| serde_json::json!({
            "name": n,
            "symbol": sym,
            "scheme": ty,
        })).collect::<Vec<_>>(),
        "built_at_unix": ts,
    });

    // Append prior manifest to history so `cinch hotpatch rollback` can revert atomically.
    let mut history: Vec<serde_json::Value> = fs::read_to_string(&history_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if let Some(prev) = prev_manifest {
        history.push(prev);
        let hist_bytes = serde_json::to_vec_pretty(&history).unwrap();
        atomic_write(&history_path, &hist_bytes)
            .map_err(|e| crate::Error::plain(format!("{}: {e}", history_path.display())))?;
    }

    let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    atomic_write(&manifest_path, &manifest_bytes)
        .map_err(|e| crate::Error::plain(format!("{}: {e}", manifest_path.display())))?;

    Ok(manifest)
}

fn cli_bundle(args: &[String]) -> i32 {
    let cfg = match parse_bundle_args("bundle", args) {
        Ok(c) => c,
        Err(code) => return code,
    };
    match build_one_bundle(&cfg) {
        Ok(manifest) => {
            if cfg.as_json {
                println!("{}", serde_json::to_string_pretty(&manifest).unwrap());
            } else {
                println!(
                    "hotpatch bundle: {} epoch={} state_repr={} strategy={} -> {}/{}",
                    manifest["module"].as_str().unwrap_or(""),
                    manifest["epoch"].as_u64().unwrap_or(0),
                    manifest["state_repr"].as_u64().unwrap_or(0),
                    manifest["strategy"].as_str().unwrap_or("drain"),
                    cfg.out_dir.display(),
                    manifest["bundle_path"].as_str().unwrap_or(""),
                );
            }
            0
        }
        Err(e) => {
            eprintln!("cinch hotpatch bundle: {e}");
            1
        }
    }
}

// ------------------------------------------------------------------ watch

fn cli_watch(args: &[String]) -> i32 {
    let cfg = match parse_bundle_args("watch", args) {
        Ok(c) => c,
        Err(code) => return code,
    };
    let watch_root = cfg
        .file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut wcfg = crate::watch_engine::WatchConfig::default();
    wcfg.settle_ms = cfg.interval_ms.min(250).max(15);
    let watcher = match crate::watch_engine::start_watcher(watch_root, wcfg) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("cinch hotpatch watch: failed to start file watcher: {e}");
            return 1;
        }
    };
    let expr = crate::watch_engine::WatchExpr::AllOf(vec![
        crate::watch_engine::WatchExpr::Type(crate::watch_engine::EntryType::File),
        crate::watch_engine::WatchExpr::AnyOf(vec![
            crate::watch_engine::WatchExpr::Suffix("cinch".into()),
            crate::watch_engine::WatchExpr::Suffix("cinchpkg".into()),
        ]),
    ]);
    let mut clock = watcher.clock();
    eprintln!(
        "cinch hotpatch watch: monitoring {} -> {} (backend={}, clock={})",
        cfg.file.display(),
        cfg.out_dir.display(),
        watcher.backend_name(),
        clock
    );

    let publish = |cfg: &BundleArgs| match build_one_bundle(cfg) {
        Ok(manifest) => {
            eprintln!(
                "[hotpatch] published {} epoch={} state_repr={} ({})",
                manifest["module"].as_str().unwrap_or(""),
                manifest["epoch"].as_u64().unwrap_or(0),
                manifest["state_repr"].as_u64().unwrap_or(0),
                manifest["bundle_path"].as_str().unwrap_or(""),
            );
        }
        Err(e) => {
            eprintln!("[hotpatch] rebuild rejected (previous epoch stays active): {e}");
        }
    };

    // Initial bundle publication.
    publish(&cfg);

    loop {
        match watcher.wait_since(&clock, &expr, None) {
            Ok(Some(batch)) => {
                clock = batch.clock;
                publish(&cfg);
            }
            Ok(None) => continue,
            Err(e) => {
                eprintln!("cinch hotpatch watch: watcher stopped: {e}");
                return 1;
            }
        }
    }
}

// ------------------------------------------------------------------ rollback

fn cli_rollback(args: &[String]) -> i32 {
    let mut manifest_path: Option<PathBuf> = None;
    let mut as_json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => as_json = true,
            "-h" | "--help" => {
                print!("{HOTPATCH_USAGE}");
                return 0;
            }
            other if other.starts_with('-') => {
                eprintln!("cinch hotpatch rollback: unknown flag `{other}`");
                return 2;
            }
            other => {
                if manifest_path.is_some() {
                    eprintln!("cinch hotpatch rollback: expected one manifest path");
                    return 2;
                }
                manifest_path = Some(PathBuf::from(other));
            }
        }
    }
    let Some(manifest_path) = manifest_path else {
        eprintln!("cinch hotpatch rollback: missing <manifest.hotpatch.json>");
        return 2;
    };

    let current: serde_json::Value = match fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
    {
        Some(v) => v,
        None => {
            eprintln!(
                "cinch hotpatch rollback: cannot read {}",
                manifest_path.display()
            );
            return 1;
        }
    };
    let mod_name = current["module"].as_str().unwrap_or("Main");
    let history_path = manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{mod_name}.hotpatch.history.json"));

    let mut history: Vec<serde_json::Value> = match fs::read_to_string(&history_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
    {
        Some(v) => v,
        None => {
            eprintln!(
                "cinch hotpatch rollback: no history file at {}",
                history_path.display()
            );
            return 1;
        }
    };
    let Some(mut prev) = history.pop() else {
        eprintln!("cinch hotpatch rollback: history is empty; nothing to roll back to");
        return 1;
    };

    let cur_repr = current["state_repr"].as_u64().unwrap_or(0);
    let prev_repr = prev["state_repr"].as_u64().unwrap_or(0);
    let authorized = current["rollback_authorized"].as_bool().unwrap_or(false) || cur_repr == prev_repr;
    if !authorized {
        eprintln!(
            "cinch hotpatch rollback: REFUSED — transition repr {prev_repr} -> {cur_repr} has no authorized rollback migration (spec §10)"
        );
        return 1;
    }

    let next_epoch = current["epoch"].as_u64().unwrap_or(0) + 1;
    if let Some(obj) = prev.as_object_mut() {
        obj.insert("epoch".into(), serde_json::json!(next_epoch));
        obj.insert("from_repr".into(), serde_json::json!(cur_repr));
        if cur_repr != prev_repr {
            if let Some(rev_sym) = current["rollback_symbol"].as_str() {
                obj.insert("migrate_symbol".into(), serde_json::json!(rev_sym));
            }
        }
        obj.insert("rolled_back_from_epoch".into(), current["epoch"].clone());
    }

    if let Err(e) = atomic_write(&history_path, &serde_json::to_vec_pretty(&history).unwrap()) {
        eprintln!("cinch hotpatch rollback: cannot update history: {e}");
        return 1;
    }
    if let Err(e) = atomic_write(&manifest_path, &serde_json::to_vec_pretty(&prev).unwrap()) {
        eprintln!("cinch hotpatch rollback: cannot write manifest: {e}");
        return 1;
    }
    if as_json {
        println!("{}", serde_json::to_string_pretty(&prev).unwrap());
    } else {
        println!(
            "hotpatch rollback: {mod_name} epoch={next_epoch} repr={cur_repr}->{prev_repr} -> {}",
            prev["bundle_path"].as_str().unwrap_or("")
        );
    }
    0
}
