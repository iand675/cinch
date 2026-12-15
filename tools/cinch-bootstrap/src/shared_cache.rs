//! Inspection, LRU touch, and garbage collection for `CINCH_SHARED_CACHE`.
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::bootstrap::{self, BootstrapContext};
use crate::json;

pub const DEFAULT_MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024; // 8 GiB
pub const DEFAULT_MAX_AGE_DAYS: u64 = 14;
const STALE_TEMP_SECS: u64 = 3600; // 1 hour

/// Best-effort mtime bump so `cache gc` evicts least-recently-used entries first.
pub fn touch_mtime(path: &Path) {
    if let Ok(file) = OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

pub fn entry_size_bytes(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            total = total.saturating_add(entry_size_bytes(&entry.path()));
        }
    }
    total
}

fn entry_mtime(path: &Path) -> SystemTime {
    if path.is_dir() {
        let mut child_latest: Option<SystemTime> = None;
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                if let Ok(m) = entry.metadata().and_then(|m| m.modified()) {
                    child_latest = Some(match child_latest {
                        Some(prev) if prev >= m => prev,
                        _ => m,
                    });
                }
            }
        }
        if let Some(m) = child_latest {
            return m;
        }
    }
    fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

fn is_temp_artifact(name: &str) -> bool {
    name.ends_with(".tmp")
        || name.ends_with(".publishing")
        || name.ends_with(".hydrating")
        || name.ends_with(".preparing")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheBucketSummary {
    pub name: &'static str,
    pub entries: usize,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheSummary {
    pub root: PathBuf,
    pub buckets: Vec<CacheBucketSummary>,
    pub total_bytes: u64,
}

fn count_bucket_entries(name: &str, dir: &Path) -> usize {
    if !dir.is_dir() {
        return 0;
    }
    match name {
        "module-cache" => {
            let mut count = 0usize;
            if let Ok(mods) = fs::read_dir(dir) {
                for m in mods.flatten() {
                    if let Ok(keys) = fs::read_dir(m.path()) {
                        count += keys.flatten().filter(|e| e.path().is_dir()).count();
                    }
                }
            }
            count
        }
        "pins" => {
            let mut count = 0usize;
            for sub in ["stage0", "seed-sources", "library-sources", "library-provider"] {
                if let Ok(entries) = fs::read_dir(dir.join(sub)) {
                    count += entries.flatten().filter(|e| e.path().is_dir()).count();
                }
            }
            count
        }
        "pgo" => fs::read_dir(dir)
            .map(|it| {
                it.flatten()
                    .filter(|e| {
                        e.file_name()
                            .to_string_lossy()
                            .ends_with(".profdata")
                    })
                    .count()
            })
            .unwrap_or(0),
        // Legacy checked base library entries (retired in Slice 8; kept here for GC).
        "base-check" => fs::read_dir(dir)
            .map(|it| {
                it.flatten()
                    .filter(|e| e.file_name().to_string_lossy().ends_with(".snap"))
                    .count()
            })
            .unwrap_or(0),
        // The seed's base library artifacts (`seed/src/base_artifact.rs`) and
        // instantiation objects (`seed/src/instantiate.rs`): one directory
        // per content key.
        "base-artifact" | "instantiation" => fs::read_dir(dir)
            .map(|it| {
                it.flatten()
                    .filter(|e| e.path().is_dir() && !is_temp_artifact(&e.file_name().to_string_lossy()))
                    .count()
            })
            .unwrap_or(0),
        _ => fs::read_dir(dir)
            .map(|it| it.flatten().count())
            .unwrap_or(0),
    }
}

pub fn inspect(cache_root: &Path) -> CacheSummary {
    let mut buckets = Vec::new();
    let mut total = 0u64;
    for name in ["pins", "shard-cache", "module-cache", "pgo", "stage3-seed", "base-check", "base-artifact", "instantiation"] {
        let p = cache_root.join(name);
        let bytes = entry_size_bytes(&p);
        let entries = count_bucket_entries(name, &p);
        total = total.saturating_add(bytes);
        buckets.push(CacheBucketSummary {
            name,
            entries,
            bytes,
        });
    }
    let roots_file = cache_root.join("module-roots.json");
    if roots_file.is_file() {
        let bytes = entry_size_bytes(&roots_file);
        total = total.saturating_add(bytes);
        buckets.push(CacheBucketSummary {
            name: "module-roots.json",
            entries: 1,
            bytes,
        });
    }
    CacheSummary {
        root: cache_root.to_path_buf(),
        buckets,
        total_bytes: total,
    }
}

#[derive(Clone, Debug)]
pub struct GcOptions {
    pub max_bytes: Option<u64>,
    pub max_age_days: Option<u64>,
    pub dry_run: bool,
}

impl Default for GcOptions {
    fn default() -> Self {
        Self {
            max_bytes: Some(DEFAULT_MAX_BYTES),
            max_age_days: Some(DEFAULT_MAX_AGE_DAYS),
            dry_run: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GcReport {
    pub before_bytes: u64,
    pub after_bytes: u64,
    pub removed_entries: usize,
    pub removed_bytes: u64,
    pub dry_run: bool,
}

#[derive(Clone, Debug)]
struct PruneCandidate {
    path: PathBuf,
    extra_paths: Vec<PathBuf>,
    bytes: u64,
    mtime: SystemTime,
    kind: &'static str,
}

fn remove_path(path: &Path) -> Result<(), String> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path).map_err(|e| format!("remove {}: {e}", path.display()))
    } else {
        fs::remove_file(path).map_err(|e| format!("remove {}: {e}", path.display()))
    }
}

fn collect_protected_pins(ctx: &BootstrapContext, pins_dir: &Path) -> BTreeSet<PathBuf> {
    let mut keep = BTreeSet::new();
    let (stage0_keys, provider_keys) = ctx.current_pin_keys();
    if let Some((snapshot_id, stage0_key)) = stage0_keys {
        keep.insert(pins_dir.join("seed-sources").join(snapshot_id));
        keep.insert(pins_dir.join("stage0").join(stage0_key));
    }
    if let Some((source_sha, dir_id)) = provider_keys {
        keep.insert(pins_dir.join("library-sources").join(source_sha));
        keep.insert(pins_dir.join("library-provider").join(dir_id));
    }
    keep
}

pub fn gc(
    ctx: &BootstrapContext,
    cache_root: &Path,
    opts: &GcOptions,
) -> Result<GcReport, String> {
    let now = SystemTime::now();
    let before_bytes = inspect(cache_root).total_bytes;
    if !cache_root.is_dir() {
        return Ok(GcReport {
            before_bytes: 0,
            after_bytes: 0,
            removed_entries: 0,
            removed_bytes: 0,
            dry_run: opts.dry_run,
        });
    }

    let mut removed_entries = 0usize;
    let mut removed_bytes = 0u64;
    let mut removed_objects: BTreeSet<String> = BTreeSet::new();

    // 1. Clean abandoned temp files/directories older than STALE_TEMP_SECS.
    let temp_cutoff = now
        .checked_sub(Duration::from_secs(STALE_TEMP_SECS))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mut scan_dirs = vec![
        cache_root.join("shard-cache"),
        cache_root.join("pgo"),
        cache_root.join("stage3-seed"),
        cache_root.join("base-check"),
        cache_root.join("base-artifact"),
        cache_root.join("instantiation"),
    ];
    for sub in ["stage0", "seed-sources", "library-sources", "library-provider"] {
        scan_dirs.push(cache_root.join("pins").join(sub));
    }
    if let Ok(mods) = fs::read_dir(cache_root.join("module-cache")) {
        for m in mods.flatten() {
            if m.path().is_dir() {
                scan_dirs.push(m.path());
            }
        }
    }
    for dir in scan_dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_temp_artifact(&name) {
                continue;
            }
            let p = entry.path();
            if entry_mtime(&p) <= temp_cutoff {
                let sz = entry_size_bytes(&p);
                if !opts.dry_run {
                    remove_path(&p)?;
                }
                removed_entries += 1;
                removed_bytes = removed_bytes.saturating_add(sz);
            }
        }
    }

    // 2. Gather prunable candidates across all buckets.
    let mut candidates: Vec<PruneCandidate> = Vec::new();

    // 2a. shard-cache/*.o
    let shard_dir = cache_root.join("shard-cache");
    if let Ok(entries) = fs::read_dir(&shard_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_temp_artifact(&name) {
                continue;
            }
            let p = entry.path();
            if p.is_file() {
                candidates.push(PruneCandidate {
                    bytes: entry_size_bytes(&p),
                    mtime: entry_mtime(&p),
                    path: p,
                    extra_paths: Vec::new(),
                    kind: "shard-object",
                });
            }
        }
    }

    // 2b. module-cache/<module>/<key>/
    let mod_cache_dir = cache_root.join("module-cache");
    if let Ok(mods) = fs::read_dir(&mod_cache_dir) {
        for m in mods.flatten() {
            let mp = m.path();
            if !mp.is_dir() {
                continue;
            }
            if let Ok(keys) = fs::read_dir(&mp) {
                for k in keys.flatten() {
                    let name = k.file_name().to_string_lossy().into_owned();
                    if is_temp_artifact(&name) {
                        continue;
                    }
                    let kp = k.path();
                    if kp.is_dir() {
                        candidates.push(PruneCandidate {
                            bytes: entry_size_bytes(&kp),
                            mtime: entry_mtime(&kp),
                            path: kp,
                            extra_paths: Vec::new(),
                            kind: "module-cache",
                        });
                    }
                }
            }
        }
    }

    // 2c. Stale pins (anything not matching the current checkout's pins).
    let pins_dir = cache_root.join("pins");
    let protected_pins = collect_protected_pins(ctx, &pins_dir);
    for sub in ["stage0", "seed-sources", "library-sources", "library-provider"] {
        let sub_dir = pins_dir.join(sub);
        let Ok(entries) = fs::read_dir(&sub_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_temp_artifact(&name) {
                continue;
            }
            let p = entry.path();
            if p.is_dir() && !protected_pins.contains(&p) {
                candidates.push(PruneCandidate {
                    bytes: entry_size_bytes(&p),
                    mtime: entry_mtime(&p),
                    path: p,
                    extra_paths: Vec::new(),
                    kind: "stale-pin",
                });
            }
        }
    }

    // 2c'. Checked base library entries: each is self-contained and keyed by
    // its compiler, so any of them can go, least recently used first.
    if let Ok(entries) = fs::read_dir(cache_root.join("base-check")) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let p = entry.path();
            if name.ends_with(".snap") && p.is_file() {
                candidates.push(PruneCandidate {
                    bytes: entry_size_bytes(&p),
                    mtime: entry_mtime(&p),
                    path: p,
                    extra_paths: Vec::new(),
                    kind: "base-check",
                });
            }
        }
    }

    // 2c''. Base library artifacts and instantiation objects: each directory
    // is self-contained and keyed by its compiler and inputs, so any of them
    // can go, least recently used first (a base artifact lookup refreshes its
    // `published` record's time; a build that recorded a pruned
    // instantiation object builds it again).
    for (bucket, stamps) in [("base-artifact", &["published", "base.o"][..]), ("instantiation", &["instantiation.o"][..])] {
        let Ok(entries) = fs::read_dir(cache_root.join(bucket)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let p = entry.path();
            if p.is_dir() && !is_temp_artifact(&name) {
                candidates.push(PruneCandidate {
                    bytes: entry_size_bytes(&p),
                    mtime: stamps
                        .iter()
                        .map(|f| p.join(f))
                        .find(|f| f.is_file())
                        .map_or_else(|| entry_mtime(&p), |f| entry_mtime(&f)),
                    path: p,
                    extra_paths: Vec::new(),
                    kind: bucket,
                });
            }
        }
    }

    // 2d. Older PGO profiles (always protect the newest profile per family).
    let pgo_dir = cache_root.join("pgo");
    if let Ok(entries) = fs::read_dir(&pgo_dir) {
        let mut by_family: BTreeMap<String, Vec<(SystemTime, PathBuf, PathBuf)>> = BTreeMap::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".profdata") {
                continue;
            }
            let stem = &name[..name.len() - ".profdata".len()];
            let family = stem
                .rsplit_once('-')
                .map(|(_, f)| f.to_string())
                .unwrap_or_else(|| "default".into());
            let data_path = entry.path();
            let json_path = data_path.with_extension("json");
            let mtime = entry_mtime(&data_path);
            by_family
                .entry(family)
                .or_default()
                .push((mtime, data_path, json_path));
        }
        for (_, mut items) in by_family {
            items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            // Keep index 0 (newest profile per family); older ones are prunable.
            for (mtime, data_path, json_path) in items.into_iter().skip(1) {
                let mut bytes = entry_size_bytes(&data_path);
                let mut extra = Vec::new();
                if json_path.is_file() {
                    bytes = bytes.saturating_add(entry_size_bytes(&json_path));
                    extra.push(json_path);
                }
                candidates.push(PruneCandidate {
                    path: data_path,
                    extra_paths: extra,
                    bytes,
                    mtime,
                    kind: "pgo-profile",
                });
            }
        }
    }

    // Sort oldest-first (LRU).
    candidates.sort_by(|a, b| a.mtime.cmp(&b.mtime).then_with(|| a.path.cmp(&b.path)));

    let age_cutoff = opts
        .max_age_days
        .and_then(|days| now.checked_sub(Duration::from_secs(days.saturating_mul(86_400))));
    let mut current_bytes = before_bytes.saturating_sub(removed_bytes);

    let mut kept_module_entries: Vec<PathBuf> = Vec::new();
    for cand in candidates {
        let too_old = age_cutoff.is_some_and(|cut| cand.mtime < cut);
        let over_budget = opts.max_bytes.is_some_and(|limit| current_bytes > limit);
        if too_old || over_budget {
            if cand.kind == "shard-object" {
                if let Some(name) = cand.path.file_name().and_then(|s| s.to_str()) {
                    removed_objects.insert(name.to_string());
                }
            }
            if !opts.dry_run {
                remove_path(&cand.path)?;
                for extra in &cand.extra_paths {
                    remove_path(extra)?;
                }
            }
            removed_entries += 1;
            removed_bytes = removed_bytes.saturating_add(cand.bytes);
            current_bytes = current_bytes.saturating_sub(cand.bytes);
        } else if cand.kind == "module-cache" {
            kept_module_entries.push(cand.path);
        }
    }

    // 3. Sweep dangling object-list files (`objects.json` / `objects.<bk>.json`) whose
    // referenced shard `.o` was pruned or missing. Keep the module-cache directory if
    // it still holds a frontend `unit.ll` (frontend-only hit) or another valid backend.
    for mod_entry in kept_module_entries {
        let mut dangling_lists: Vec<PathBuf> = Vec::new();
        let mut valid_lists = 0usize;
        if let Ok(entries) = fs::read_dir(&mod_entry) {
            for ent in entries.flatten() {
                let path = ent.path();
                let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let is_obj_list =
                    name == "objects.json" || (name.starts_with("objects.") && name.ends_with(".json"));
                if !is_obj_list || !path.is_file() {
                    continue;
                }
                let dangling = match fs::read_to_string(&path)
                    .ok()
                    .and_then(|t| json::parse(&t).ok())
                    .and_then(|j| j.as_array().cloned())
                {
                    None => true,
                    Some(arr) => arr.iter().any(|v| {
                        let Some(obj_name) = v.as_str() else {
                            return true;
                        };
                        removed_objects.contains(obj_name) || !shard_dir.join(obj_name).is_file()
                    }),
                };
                if dangling {
                    dangling_lists.push(path);
                } else {
                    valid_lists += 1;
                }
            }
        }
        let has_frontend = mod_entry.join("unit.ll").is_file();
        if !has_frontend && valid_lists == 0 {
            let sz = entry_size_bytes(&mod_entry);
            if !opts.dry_run {
                remove_path(&mod_entry)?;
            }
            removed_entries += 1;
            removed_bytes = removed_bytes.saturating_add(sz);
            current_bytes = current_bytes.saturating_sub(sz);
        } else {
            for path in dangling_lists {
                let sz = entry_size_bytes(&path);
                if !opts.dry_run {
                    remove_path(&path)?;
                }
                removed_entries += 1;
                removed_bytes = removed_bytes.saturating_add(sz);
                current_bytes = current_bytes.saturating_sub(sz);
            }
        }
    }

    // 4. Clean empty module directories under module-cache/.
    if !opts.dry_run {
        if let Ok(mods) = fs::read_dir(&mod_cache_dir) {
            for m in mods.flatten() {
                let mp = m.path();
                if mp.is_dir()
                    && fs::read_dir(&mp)
                        .map(|mut it| it.next().is_none())
                        .unwrap_or(false)
                {
                    let _ = fs::remove_dir(&mp);
                }
            }
        }
    }

    let after_bytes = if opts.dry_run {
        current_bytes
    } else {
        inspect(cache_root).total_bytes
    };
    Ok(GcReport {
        before_bytes,
        after_bytes,
        removed_entries,
        removed_bytes,
        dry_run: opts.dry_run,
    })
}

pub fn clear(cache_root: &Path) -> Result<u64, String> {
    let before = inspect(cache_root).total_bytes;
    if cache_root.exists() {
        fs::remove_dir_all(cache_root)
            .map_err(|e| format!("remove {}: {e}", cache_root.display()))?;
    }
    Ok(before)
}

pub fn print_status(cache_root: &Path) {
    let summary = inspect(cache_root);
    println!(
        "shared-cache: {} (total {})",
        summary.root.display(),
        bootstrap::format_bytes(summary.total_bytes)
    );
    for bucket in &summary.buckets {
        println!(
            "  {:<18} {:>10}  ({} {})",
            bucket.name,
            bootstrap::format_bytes(bucket.bytes),
            bucket.entries,
            if bucket.entries == 1 { "entry" } else { "entries" }
        );
    }
    if summary.total_bytes > DEFAULT_MAX_BYTES {
        println!(
            "hint: shared cache exceeds {}; run `tooling/bootstrap.sh cache gc` to prune old entries",
            bootstrap::format_bytes(DEFAULT_MAX_BYTES)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys;

    fn set_age_days(path: &Path, days: u64) {
        let ts = SystemTime::now()
            .checked_sub(Duration::from_secs(days * 86_400))
            .unwrap();
        let f = OpenOptions::new().write(true).open(path).unwrap();
        f.set_modified(ts).unwrap();
    }

    #[test]
    fn gc_evicts_old_entries_and_dangling_modules_while_protecting_active_pins_and_stage3() {
        let dir = sys::TempDir::new("shared-cache-gc-").unwrap();
        let cache = dir.path().join("cache");
        let mut ctx = BootstrapContext::from_env();
        ctx.root = sys::find_repo_root();
        ctx.build = dir.path().join("build");
        ctx.shared_cache = Some(cache.clone());

        // Active pin + stale pin.
        let (stage0_keys, _) = ctx.current_pin_keys();
        let (_, active_stage0_key) = stage0_keys.unwrap();
        let active_pin = cache.join("pins/stage0").join(&active_stage0_key);
        let stale_pin = cache.join("pins/stage0/stale-old-pin");
        fs::create_dir_all(&active_pin).unwrap();
        fs::create_dir_all(&stale_pin).unwrap();
        fs::write(active_pin.join("cinch"), vec![b'A'; 1024]).unwrap();
        fs::write(stale_pin.join("cinch"), vec![b'S'; 1024]).unwrap();
        set_age_days(&active_pin.join("cinch"), 30);
        set_age_days(&stale_pin.join("cinch"), 30);

        // Protected stage3-seed.
        let seed_dir = cache.join("stage3-seed").join(ctx.host_cache_key());
        fs::create_dir_all(&seed_dir).unwrap();
        fs::write(seed_dir.join("cinch"), vec![b'3'; 1024]).unwrap();
        set_age_days(&seed_dir.join("cinch"), 30);

        // Shard objects: one old (evicted), one recent (kept).
        let shard_dir = cache.join("shard-cache");
        fs::create_dir_all(&shard_dir).unwrap();
        let old_obj = shard_dir.join("old.o");
        let new_obj = shard_dir.join("new.o");
        fs::write(&old_obj, vec![b'O'; 4096]).unwrap();
        fs::write(&new_obj, vec![b'N'; 4096]).unwrap();
        set_age_days(&old_obj, 20);

        // Module-cache entry referencing old.o (even though recent, must be swept as dangling!)
        // and one referencing new.o (must stay!).
        let mod_old = cache.join("module-cache/Cinch.Old/key1");
        let mod_new = cache.join("module-cache/Cinch.New/key2");
        fs::create_dir_all(&mod_old).unwrap();
        fs::create_dir_all(&mod_new).unwrap();
        fs::write(mod_old.join("objects.json"), "[\"old.o\"]\n").unwrap();
        fs::write(mod_new.join("objects.json"), "[\"new.o\"]\n").unwrap();

        // Dry run removes nothing.
        let dry = gc(
            &ctx,
            &cache,
            &GcOptions {
                max_bytes: None,
                max_age_days: Some(14),
                dry_run: true,
            },
        )
        .unwrap();
        assert!(dry.removed_entries >= 3);
        assert!(stale_pin.exists());
        assert!(old_obj.exists());
        assert!(mod_old.exists());

        // Real GC removes stale pin, old.o, and dangling mod_old, while protecting active pin, stage3-seed, new.o, mod_new.
        let report = gc(
            &ctx,
            &cache,
            &GcOptions {
                max_bytes: None,
                max_age_days: Some(14),
                dry_run: false,
            },
        )
        .unwrap();
        assert!(report.removed_bytes >= 1024 + 4096);
        assert!(active_pin.is_dir(), "active pin must be protected");
        assert!(seed_dir.join("cinch").is_file(), "stage3 seed must be protected");
        assert!(!stale_pin.exists(), "stale pin must be pruned");
        assert!(!old_obj.exists(), "old shard object must be pruned");
        assert!(!mod_old.exists(), "dangling module-cache entry must be swept");
        assert!(new_obj.is_file(), "recent shard object must be kept");
        assert!(mod_new.is_dir(), "valid recent module-cache entry must be kept");
    }

    #[test]
    fn gc_enforces_size_cap_oldest_first() {
        let dir = sys::TempDir::new("shared-cache-cap-").unwrap();
        let cache = dir.path().join("cache");
        let mut ctx = BootstrapContext::from_env();
        ctx.root = sys::find_repo_root();
        ctx.build = dir.path().join("build");
        ctx.shared_cache = Some(cache.clone());

        let shard_dir = cache.join("shard-cache");
        fs::create_dir_all(&shard_dir).unwrap();
        let a = shard_dir.join("a.o");
        let b = shard_dir.join("b.o");
        let c = shard_dir.join("c.o");
        fs::write(&a, vec![1u8; 5000]).unwrap();
        fs::write(&b, vec![2u8; 5000]).unwrap();
        fs::write(&c, vec![3u8; 5000]).unwrap();
        set_age_days(&a, 3);
        set_age_days(&b, 2);
        set_age_days(&c, 1);

        let report = gc(
            &ctx,
            &cache,
            &GcOptions {
                max_bytes: Some(7000),
                max_age_days: None,
                dry_run: false,
            },
        )
        .unwrap();
        assert_eq!(report.removed_entries, 2);
        assert!(report.after_bytes <= 7000);
        assert!(!a.exists());
        assert!(!b.exists());
        assert!(c.is_file());

        let freed = clear(&cache).unwrap();
        assert_eq!(freed, 5000);
        assert!(!cache.exists());
    }

    #[test]
    fn status_counts_and_gc_prunes_base_check_entries() {
        let dir = sys::TempDir::new("shared-cache-base-check-").unwrap();
        let cache = dir.path().join("cache");
        let mut ctx = BootstrapContext::from_env();
        ctx.root = sys::find_repo_root();
        ctx.build = dir.path().join("build");
        ctx.shared_cache = Some(cache.clone());

        let bucket = cache.join("base-check");
        fs::create_dir_all(&bucket).unwrap();
        let old = bucket.join("old.snap");
        let new = bucket.join("new.snap");
        let torn = bucket.join("old.snap.123.0.tmp");
        fs::write(&old, vec![b'o'; 2048]).unwrap();
        fs::write(&new, vec![b'n'; 2048]).unwrap();
        fs::write(&torn, vec![b't'; 512]).unwrap();
        set_age_days(&old, 20);
        set_age_days(&torn, 1);

        let summary = inspect(&cache);
        let base = summary.buckets.iter().find(|b| b.name == "base-check").unwrap();
        assert_eq!(base.entries, 2, "temporary files are not entries");
        assert_eq!(base.bytes, 2048 * 2 + 512);

        gc(
            &ctx,
            &cache,
            &GcOptions { max_bytes: None, max_age_days: Some(14), dry_run: false },
        )
        .unwrap();
        assert!(!old.exists(), "an entry past the age limit is pruned");
        assert!(!torn.exists(), "an abandoned temporary file is pruned");
        assert!(new.is_file(), "a recent entry is kept");
    }

    #[test]
    fn status_counts_and_gc_prunes_keyed_directory_buckets() {
        for (bucket, object) in [("base-artifact", "base.o"), ("instantiation", "instantiation.o")] {
            let dir = sys::TempDir::new("shared-cache-keyed-dir-").unwrap();
            let cache = dir.path().join("cache");
            let mut ctx = BootstrapContext::from_env();
            ctx.root = sys::find_repo_root();
            ctx.build = dir.path().join("build");
            ctx.shared_cache = Some(cache.clone());

            let root = cache.join(bucket);
            let old = root.join("old");
            let new = root.join("new");
            let torn = root.join("old.123.0.tmp");
            for artifact in [&old, &new, &torn] {
                fs::create_dir_all(artifact).unwrap();
                fs::write(artifact.join(object), vec![b'o'; 1024]).unwrap();
            }
            set_age_days(&old.join(object), 20);

            let summary = inspect(&cache);
            let entry = summary.buckets.iter().find(|b| b.name == bucket).unwrap();
            assert_eq!(entry.entries, 2, "{bucket}: a build in progress is not an entry");

            gc(
                &ctx,
                &cache,
                &GcOptions { max_bytes: None, max_age_days: Some(14), dry_run: false },
            )
            .unwrap();
            assert!(!old.exists(), "{bucket}: an entry past the age limit is pruned");
            assert!(torn.is_dir(), "{bucket}: a build in progress is not an age candidate");
            assert!(new.is_dir(), "{bucket}: a recent entry is kept");
        }
    }

    #[test]
    fn gc_prunes_dangling_backend_lists_while_preserving_frontend_unit_ll() {
        let dir = sys::TempDir::new("shared-cache-decoupled-").unwrap();
        let cache = dir.path().join("cache");
        let mut ctx = BootstrapContext::from_env();
        ctx.root = sys::find_repo_root();
        ctx.build = dir.path().join("build");
        ctx.shared_cache = Some(cache.clone());

        let shard_dir = cache.join("shard-cache");
        fs::create_dir_all(&shard_dir).unwrap();
        let old_obj = shard_dir.join("old.o");
        let fresh_obj = shard_dir.join("fresh.o");
        fs::write(&old_obj, vec![b'O'; 4096]).unwrap();
        fs::write(&fresh_obj, vec![b'F'; 4096]).unwrap();
        set_age_days(&old_obj, 20);

        let mod_entry = cache.join("module-cache/Cinch.Demo/fe-key");
        fs::create_dir_all(&mod_entry).unwrap();
        fs::write(mod_entry.join("unit.ll"), b"; ir\n").unwrap();
        fs::write(mod_entry.join("objects.bk_old.json"), "[\"old.o\"]\n").unwrap();
        fs::write(mod_entry.join("objects.bk_new.json"), "[\"fresh.o\"]\n").unwrap();

        let mod_fe_only = cache.join("module-cache/Cinch.FeOnly/fe-key2");
        fs::create_dir_all(&mod_fe_only).unwrap();
        fs::write(mod_fe_only.join("unit.ll"), b"; ir2\n").unwrap();
        fs::write(mod_fe_only.join("objects.bk_old.json"), "[\"old.o\"]\n").unwrap();

        gc(
            &ctx,
            &cache,
            &GcOptions {
                max_bytes: None,
                max_age_days: Some(14),
                dry_run: false,
            },
        )
        .unwrap();

        assert!(!old_obj.exists());
        assert!(fresh_obj.is_file());
        assert!(mod_entry.join("unit.ll").is_file());
        assert!(!mod_entry.join("objects.bk_old.json").exists());
        assert!(mod_entry.join("objects.bk_new.json").is_file());
        assert!(mod_fe_only.join("unit.ll").is_file());
        assert!(!mod_fe_only.join("objects.bk_old.json").exists());
    }
}
