//! Watchman-class file watching engine shared by `cinchruntime` (`Effect.Watch`,
//! self-hosted compiler `--watch-*`) and the `cinch` CLI (`cinch watch`,
//! `cinch hotpatch watch`).
//!
//! Zero external crate dependencies: pure Rust `std` layered over a thin
//! `OsWatchDriver` trait implemented via Linux `inotify`+`ppoll`, Darwin
//! `kqueue` `EVFILT_VNODE`, or a portable recrawl fallback.
//!
//! Watchman guarantees implemented here:
//! - **Monotonic logical clocks** (`c:<instance>:<tick>`) with `since` queries
//!   and `is_fresh_instance` recovery on restart or kernel queue overflow.
//! - **Cookie synchronization barriers** (`.cinch-watch-cookie-*`) proving the
//!   in-memory tree index has caught up with all prior filesystem writes.
//! - **Settle debouncing** (`settle_ms` / `max_settle_ms`) coalescing rapid
//!   multi-step editor saves and VCS checkouts into one atomic batch.
//! - **Content-hash deduplication** ignoring no-op saves (`:w`, `touch`) that
//!   preserve identical file bytes.
//! - **Atomic save & nested-directory race immunity** (recursively watches and
//!   crawls newly created directories immediately).
//! - **Structured Watchman expression queries** (`AllOf`, `AnyOf`, `Not`,
//!   `Suffix`, `Glob`, `DirName`, `FileType`, `Exists`) plus `.watchmanconfig`
//!   and `.cinchwatchignore` support.
//! - **`state-enter` / `state-leave` deferral** pausing subscriber delivery
//!   during VCS checkouts or multi-file codegen bursts and flushing once clean.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

pub const COOKIE_PREFIX: &str = ".cinch-watch-cookie-";
const MAX_HASH_BYTES: u64 = 4 * 1024 * 1024;
static NEXT_INSTANCE_SEQ: AtomicU64 = AtomicU64::new(1);
static NEXT_COOKIE_SEQ: AtomicU64 = AtomicU64::new(1);

// ---------------------------------------------------------------------------
// OS Driver Abstraction
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum RawOsEvent {
    PathTouched {
        rel_path: String,
        is_dir: bool,
    },
    DirChanged {
        rel_dir: String,
    },
    Renamed {
        from_rel: String,
        to_rel: String,
        is_dir: bool,
    },
    CookieObserved(String),
    Overflow,
    Wakeup,
}

pub trait WakeTrigger: Send + Sync {
    fn wake(&self);
}

pub trait OsWatchDriver: Send + 'static {
    fn backend_name(&self) -> &'static str;
    fn is_event_driven(&self) -> bool;
    fn add_dir(&mut self, abs_dir: &Path, rel_dir: &str) -> Result<(), String>;
    fn remove_dir(&mut self, rel_dir: &str);
    fn rename_dir(&mut self, old_rel: &str, new_rel: &str);
    /// Update a per-file watch, if the backend needs one. A new registration
    /// requires a fresh metadata snapshot so writes before registration are indexed.
    fn update_file_watch(
        &mut self,
        _abs: &Path,
        _rel: &str,
        _metadata: Option<&fs::Metadata>,
    ) -> bool {
        false
    }
    fn watched_dir_count(&self) -> usize;
    fn wait_events(
        &mut self,
        timeout_ms: Option<u64>,
        out: &mut Vec<RawOsEvent>,
    ) -> Result<(), String>;
    fn wake_handle(&self) -> Arc<dyn WakeTrigger>;
}

/// Portable recrawl driver used on targets without native kernel directory
/// notifications (e.g. WASI) or as a graceful fallback if kernel limits fail.
pub struct PollDriver {
    poll_ms: u64,
    watched: HashSet<String>,
    wake: Arc<PollWake>,
}

struct PollWake {
    pair: (Mutex<bool>, Condvar),
}

impl WakeTrigger for PollWake {
    fn wake(&self) {
        let mut flag = self.pair.0.lock().unwrap_or_else(|e| e.into_inner());
        *flag = true;
        self.pair.1.notify_all();
    }
}

impl PollDriver {
    pub fn new(poll_ms: u64) -> Self {
        Self {
            poll_ms: poll_ms.max(25),
            watched: HashSet::new(),
            wake: Arc::new(PollWake {
                pair: (Mutex::new(false), Condvar::new()),
            }),
        }
    }
}

impl OsWatchDriver for PollDriver {
    fn backend_name(&self) -> &'static str {
        "poll"
    }
    fn is_event_driven(&self) -> bool {
        false
    }
    fn add_dir(&mut self, _abs_dir: &Path, rel_dir: &str) -> Result<(), String> {
        self.watched.insert(rel_dir.to_string());
        Ok(())
    }
    fn remove_dir(&mut self, rel_dir: &str) {
        self.watched.remove(rel_dir);
    }
    fn rename_dir(&mut self, old_rel: &str, new_rel: &str) {
        if self.watched.remove(old_rel) {
            self.watched.insert(new_rel.to_string());
        }
    }
    fn watched_dir_count(&self) -> usize {
        self.watched.len()
    }
    fn wait_events(
        &mut self,
        timeout_ms: Option<u64>,
        out: &mut Vec<RawOsEvent>,
    ) -> Result<(), String> {
        let wait_ms = timeout_ms.unwrap_or(self.poll_ms).min(self.poll_ms);
        let mut flag = self.wake.pair.0.lock().unwrap_or_else(|e| e.into_inner());
        if !*flag {
            let (guard, _) = self
                .wake
                .pair
                .1
                .wait_timeout(flag, Duration::from_millis(wait_ms))
                .unwrap_or_else(|e| e.into_inner());
            flag = guard;
        }
        if *flag {
            *flag = false;
            out.push(RawOsEvent::Wakeup);
        } else {
            out.push(RawOsEvent::DirChanged {
                rel_dir: String::new(),
            });
        }
        Ok(())
    }
    fn wake_handle(&self) -> Arc<dyn WakeTrigger> {
        self.wake.clone()
    }
}

// ---------------------------------------------------------------------------
// Configuration, Types, and Structured Watchman Queries
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct WatchConfig {
    pub settle_ms: u64,
    pub max_settle_ms: u64,
    pub ignore_unchanged_content: bool,
    pub use_default_ignores: bool,
    pub load_project_config: bool,
    pub extra_ignore_dirs: Vec<String>,
    pub extra_ignore_globs: Vec<String>,
    pub poll_fallback_ms: u64,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            settle_ms: 30,
            max_settle_ms: 500,
            ignore_unchanged_content: true,
            use_default_ignores: true,
            load_project_config: true,
            extra_ignore_dirs: Vec::new(),
            extra_ignore_globs: Vec::new(),
            poll_fallback_ms: 200,
        }
    }
}

impl WatchConfig {
    /// Parse a compact JSON configuration string (from FFI / `Effect.Watch`).
    /// Empty string uses `WatchConfig::default()`.
    pub fn from_json_str(raw: &str) -> Self {
        let mut cfg = Self::default();
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == "{}" {
            return cfg;
        }
        if let Some(v) = json_get_u64(trimmed, "settle_ms") {
            cfg.settle_ms = v;
        }
        if let Some(v) = json_get_u64(trimmed, "max_settle_ms") {
            cfg.max_settle_ms = v;
        }
        if let Some(v) = json_get_bool(trimmed, "ignore_unchanged_content") {
            cfg.ignore_unchanged_content = v;
        }
        if let Some(v) = json_get_bool(trimmed, "use_default_ignores") {
            cfg.use_default_ignores = v;
        }
        if let Some(v) = json_get_bool(trimmed, "load_project_config") {
            cfg.load_project_config = v;
        }
        if let Some(dirs) = json_get_string_array(trimmed, "ignore_dirs") {
            cfg.extra_ignore_dirs.extend(dirs);
        }
        if let Some(globs) = json_get_string_array(trimmed, "ignore_globs") {
            cfg.extra_ignore_globs.extend(globs);
        }
        cfg
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Created,
    Modified,
    Deleted,
    MetadataChanged,
}

impl ChangeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ChangeKind::Created => "created",
            ChangeKind::Modified => "modified",
            ChangeKind::Deleted => "deleted",
            ChangeKind::MetadataChanged => "metadata",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryType {
    File,
    Dir,
}

#[derive(Debug, Clone)]
pub enum WatchExpr {
    MatchAll,
    Exists,
    Suffix(String),
    Glob(String),
    DirName(String),
    Type(EntryType),
    AllOf(Vec<WatchExpr>),
    AnyOf(Vec<WatchExpr>),
    Not(Box<WatchExpr>),
}

impl WatchExpr {
    pub fn matches(&self, entry: &FileEntry) -> bool {
        match self {
            WatchExpr::MatchAll => true,
            WatchExpr::Exists => entry.exists,
            WatchExpr::Suffix(ext) => {
                let ext = ext.trim_start_matches('.');
                match entry.rel_path.rsplit_once('.') {
                    Some((_, actual)) => actual == ext,
                    None => false,
                }
            }
            WatchExpr::Glob(pat) => glob_matches(pat, &entry.rel_path),
            WatchExpr::DirName(dir) => {
                let d = dir.trim_matches('/');
                if d.is_empty() {
                    true
                } else {
                    entry.rel_path == d
                        || entry
                            .rel_path
                            .strip_prefix(d)
                            .is_some_and(|rest| rest.starts_with('/'))
                }
            }
            WatchExpr::Type(EntryType::File) => !entry.is_dir,
            WatchExpr::Type(EntryType::Dir) => entry.is_dir,
            WatchExpr::AllOf(xs) => xs.iter().all(|e| e.matches(entry)),
            WatchExpr::AnyOf(xs) => xs.iter().any(|e| e.matches(entry)),
            WatchExpr::Not(inner) => !inner.matches(entry),
        }
    }

    /// Parse a Watchman filter expression from JSON or shorthand syntax:
    /// - `""` / `"*"` -> `MatchAll`
    /// - `"suffix:cinch,cinchpkg"` -> `AnyOf([Suffix("cinch"), Suffix("cinchpkg")])`
    /// - `"glob:src/**/*.cinch"` -> `Glob("src/**/*.cinch")`
    /// - JSON object: `{"suffix":["cinch"],"glob":"**/*.cinch","dir":"src","files_only":true,"exists_only":false}`
    pub fn parse_filter(raw: &str) -> WatchExpr {
        let s = raw.trim();
        if s.is_empty() || s == "*" || s == "{}" {
            return WatchExpr::MatchAll;
        }
        if s.starts_with('{') {
            let mut terms = Vec::new();
            if let Some(suffixes) = json_get_string_array(s, "suffix") {
                if suffixes.len() == 1 {
                    terms.push(WatchExpr::Suffix(suffixes[0].clone()));
                } else if !suffixes.is_empty() {
                    terms.push(WatchExpr::AnyOf(
                        suffixes.into_iter().map(WatchExpr::Suffix).collect(),
                    ));
                }
            } else if let Some(suf) = json_get_string(s, "suffix") {
                terms.push(WatchExpr::Suffix(suf));
            }
            if let Some(globs) = json_get_string_array(s, "glob") {
                if globs.len() == 1 {
                    terms.push(WatchExpr::Glob(globs[0].clone()));
                } else if !globs.is_empty() {
                    terms.push(WatchExpr::AnyOf(
                        globs.into_iter().map(WatchExpr::Glob).collect(),
                    ));
                }
            } else if let Some(glob) = json_get_string(s, "glob") {
                terms.push(WatchExpr::Glob(glob));
            }
            if let Some(dir) = json_get_string(s, "dir") {
                terms.push(WatchExpr::DirName(dir));
            }
            if json_get_bool(s, "files_only") == Some(true) {
                terms.push(WatchExpr::Type(EntryType::File));
            }
            if json_get_bool(s, "dirs_only") == Some(true) {
                terms.push(WatchExpr::Type(EntryType::Dir));
            }
            if json_get_bool(s, "exists_only") == Some(true) {
                terms.push(WatchExpr::Exists);
            }
            if let Some(excludes) = json_get_string_array(s, "exclude") {
                for pat in excludes {
                    terms.push(WatchExpr::Not(Box::new(WatchExpr::Glob(pat))));
                }
            }
            return match terms.len() {
                0 => WatchExpr::MatchAll,
                1 => terms.into_iter().next().unwrap(),
                _ => WatchExpr::AllOf(terms),
            };
        }
        if let Some(rest) = s.strip_prefix("suffix:") {
            let exts: Vec<WatchExpr> = rest
                .split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(|x| WatchExpr::Suffix(x.to_string()))
                .collect();
            return match exts.len() {
                0 => WatchExpr::MatchAll,
                1 => exts.into_iter().next().unwrap(),
                _ => WatchExpr::AnyOf(exts),
            };
        }
        if let Some(rest) = s.strip_prefix("glob:") {
            let globs: Vec<WatchExpr> = rest
                .split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(|x| WatchExpr::Glob(x.to_string()))
                .collect();
            return match globs.len() {
                0 => WatchExpr::MatchAll,
                1 => globs.into_iter().next().unwrap(),
                _ => WatchExpr::AnyOf(globs),
            };
        }
        if let Some(rest) = s.strip_prefix("dir:") {
            return WatchExpr::DirName(rest.trim().to_string());
        }
        WatchExpr::Glob(s.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub rel_path: String,
    pub exists: bool,
    pub is_dir: bool,
    pub size: u64,
    pub mtime_ns: i128,
    pub ctime_ns: i128,
    pub ino: u64,
    pub content_hash: u64,
    pub cclock: u64,
    pub oclock: u64,
    pub last_kind: ChangeKind,
}

#[derive(Debug, Clone)]
pub struct WatchEvent {
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub exists: bool,
    pub is_dir: bool,
    pub size: u64,
    pub content_hash: u64,
    pub kind: ChangeKind,
    pub cclock: u64,
    pub oclock: u64,
}

#[derive(Debug, Clone)]
pub struct QueryResult {
    pub clock: String,
    pub is_fresh_instance: bool,
    pub events: Vec<WatchEvent>,
}

impl QueryResult {
    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(128 + self.events.len() * 120);
        out.push_str("{\"clock\":\"");
        json_escape_into(&self.clock, &mut out);
        out.push_str("\",\"is_fresh_instance\":");
        out.push_str(if self.is_fresh_instance {
            "true"
        } else {
            "false"
        });
        out.push_str(",\"events\":[");
        for (idx, ev) in self.events.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push_str("{\"path\":\"");
            json_escape_into(&ev.rel_path, &mut out);
            out.push_str("\",\"kind\":\"");
            out.push_str(ev.kind.as_str());
            out.push_str("\",\"exists\":");
            out.push_str(if ev.exists { "true" } else { "false" });
            out.push_str(",\"is_dir\":");
            out.push_str(if ev.is_dir { "true" } else { "false" });
            out.push_str(",\"size\":");
            out.push_str(&ev.size.to_string());
            out.push_str(",\"hash\":\"");
            out.push_str(&format!("{:016x}", ev.content_hash));
            out.push_str("\",\"oclock\":");
            out.push_str(&ev.oclock.to_string());
            out.push('}');
        }
        out.push_str("]}");
        out
    }
}

#[derive(Debug, Clone)]
pub struct WatchStats {
    pub root: String,
    pub backend: String,
    pub clock: String,
    pub watched_dirs: usize,
    pub indexed_files: usize,
    pub tombstones: usize,
    pub clock_ticks: u64,
    pub overflows: u64,
    pub recrawls: u64,
    pub cookies_synced: u64,
    pub settled_batches: u64,
    pub active_states: Vec<String>,
}

impl WatchStats {
    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(256);
        out.push_str("{\"root\":\"");
        json_escape_into(&self.root, &mut out);
        out.push_str("\",\"backend\":\"");
        json_escape_into(&self.backend, &mut out);
        out.push_str("\",\"clock\":\"");
        json_escape_into(&self.clock, &mut out);
        out.push_str("\",\"watched_dirs\":");
        out.push_str(&self.watched_dirs.to_string());
        out.push_str(",\"indexed_files\":");
        out.push_str(&self.indexed_files.to_string());
        out.push_str(",\"tombstones\":");
        out.push_str(&self.tombstones.to_string());
        out.push_str(",\"clock_ticks\":");
        out.push_str(&self.clock_ticks.to_string());
        out.push_str(",\"overflows\":");
        out.push_str(&self.overflows.to_string());
        out.push_str(",\"recrawls\":");
        out.push_str(&self.recrawls.to_string());
        out.push_str(",\"cookies_synced\":");
        out.push_str(&self.cookies_synced.to_string());
        out.push_str(",\"settled_batches\":");
        out.push_str(&self.settled_batches.to_string());
        out.push_str(",\"active_states\":[");
        for (i, st) in self.active_states.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('"');
            json_escape_into(st, &mut out);
            out.push('"');
        }
        out.push_str("]}");
        out
    }
}

// ---------------------------------------------------------------------------
// Ignore Rules (.watchmanconfig, .cinchwatchignore, built-in VCS/editor rules)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct IgnoreMatcher {
    ignored_dir_names: HashSet<String>,
    ignored_rel_dirs: HashSet<String>,
    ignored_globs: Vec<String>,
}

impl IgnoreMatcher {
    fn build(root: &Path, cfg: &mut WatchConfig) -> Self {
        let mut ignored_dir_names = HashSet::new();
        let mut ignored_rel_dirs = HashSet::new();
        let mut ignored_globs = Vec::new();

        if cfg.use_default_ignores {
            for d in [
                ".git",
                ".jj",
                ".hg",
                ".svn",
                "target",
                "node_modules",
                ".cinch-self-tests",
                ".cinch-cache",
            ] {
                ignored_dir_names.insert(d.to_string());
            }
            for pat in ["*.swp", "*.swo", "*.swx", "*~", ".#*", "#*#", "4913"] {
                ignored_globs.push(pat.to_string());
            }
        }

        if cfg.load_project_config {
            // Load `.watchmanconfig` if present.
            let wm_path = root.join(".watchmanconfig");
            if let Ok(text) = fs::read_to_string(&wm_path) {
                if let Some(dirs) = json_get_string_array(&text, "ignore_dirs") {
                    for d in dirs {
                        let clean = normalize_rel(&d);
                        if !clean.is_empty() {
                            if clean.contains('/') {
                                ignored_rel_dirs.insert(clean);
                            } else {
                                ignored_dir_names.insert(clean);
                            }
                        }
                    }
                }
                if let Some(settle) = json_get_u64(&text, "settle") {
                    cfg.settle_ms = settle;
                }
            }
            // Load `.cinchwatchignore` if present.
            let cwi_path = root.join(".cinchwatchignore");
            if let Ok(text) = fs::read_to_string(&cwi_path) {
                for raw_line in text.lines() {
                    let line = raw_line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    if let Some(dir) = line.strip_suffix('/') {
                        let clean = normalize_rel(dir);
                        if clean.contains('/') {
                            ignored_rel_dirs.insert(clean);
                        } else if !clean.is_empty() {
                            ignored_dir_names.insert(clean);
                        }
                    } else {
                        ignored_globs.push(line.to_string());
                    }
                }
            }
        }

        for d in &cfg.extra_ignore_dirs {
            let clean = normalize_rel(d);
            if clean.contains('/') {
                ignored_rel_dirs.insert(clean);
            } else if !clean.is_empty() {
                ignored_dir_names.insert(clean);
            }
        }
        ignored_globs.extend(cfg.extra_ignore_globs.iter().cloned());

        Self {
            ignored_dir_names,
            ignored_rel_dirs,
            ignored_globs,
        }
    }

    fn is_ignored(&self, rel_path: &str) -> bool {
        if rel_path.is_empty() {
            return false;
        }
        let base = rel_path.rsplit('/').next().unwrap_or(rel_path);
        if base.starts_with(COOKIE_PREFIX) {
            return true;
        }
        for segment in rel_path.split('/') {
            if self.ignored_dir_names.contains(segment) {
                return true;
            }
        }
        for rel_dir in &self.ignored_rel_dirs {
            if rel_path == rel_dir
                || rel_path
                    .strip_prefix(rel_dir.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
            {
                return true;
            }
        }
        for pat in &self.ignored_globs {
            if pat.contains('/') {
                if glob_matches(pat, rel_path) {
                    return true;
                }
            } else if glob_matches(pat, base) {
                return true;
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// Watchman Engine State & Background Thread
// ---------------------------------------------------------------------------

struct SharedState {
    instance_id: String,
    tick: u64,
    /// Any query with `since_tick < fresh_before_tick` receives
    /// `is_fresh_instance = true` (initial crawl or after overflow recovery).
    fresh_before_tick: u64,
    entries: BTreeMap<String, FileEntry>,
    active_states: BTreeMap<String, usize>,
    observed_cookies: HashSet<String>,
    recrawl_requested: bool,
    watched_dirs: usize,
    overflows: u64,
    recrawls: u64,
    cookies_synced: u64,
    settled_batches: u64,
    closed: bool,
}

impl SharedState {
    fn format_clock(&self) -> String {
        format!("c:{}:{}", self.instance_id, self.tick)
    }

    fn parse_since(&self, since: &str) -> Option<u64> {
        let s = since.trim();
        let rest = s.strip_prefix("c:")?;
        let (inst, tick_s) = rest.rsplit_once(':')?;
        if inst != self.instance_id {
            return None;
        }
        let t = tick_s.parse::<u64>().ok()?;
        if t < self.fresh_before_tick {
            return None;
        }
        Some(t)
    }
}

pub struct Watcher {
    root: PathBuf,
    backend_name: &'static str,
    event_driven: bool,
    state: Arc<(Mutex<SharedState>, Condvar)>,
    shutdown: Arc<AtomicBool>,
    wake: Arc<dyn WakeTrigger>,
    worker: Option<JoinHandle<()>>,
}

impl Watcher {
    pub fn start<D: OsWatchDriver>(
        root: &Path,
        mut cfg: WatchConfig,
        mut driver: D,
    ) -> Result<Self, String> {
        let canonical = fs::canonicalize(root)
            .map_err(|e| format!("cannot watch `{}`: {e}", root.display()))?;
        if !canonical.is_dir() {
            return Err(format!(
                "watch root `{}` is not a directory",
                canonical.display()
            ));
        }

        let matcher = IgnoreMatcher::build(&canonical, &mut cfg);
        let backend_name = driver.backend_name();
        let event_driven = driver.is_event_driven();
        let wake = driver.wake_handle();

        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let seq = NEXT_INSTANCE_SEQ.fetch_add(1, Ordering::Relaxed);
        let instance_id = format!("{now_secs:x}-{}-{seq}", std::process::id());

        let mut initial_entries = BTreeMap::new();
        // Register root + recursive directories and perform initial crawl BEFORE
        // returning so the initial clock reflects the complete starting tree.
        crawl_and_watch_dir(
            &canonical,
            "",
            &matcher,
            &mut driver,
            &mut initial_entries,
            1,
        )?;
        let watched_dirs = driver.watched_dir_count();

        let state = Arc::new((
            Mutex::new(SharedState {
                instance_id,
                tick: 1,
                fresh_before_tick: 1,
                entries: initial_entries,
                active_states: BTreeMap::new(),
                observed_cookies: HashSet::new(),
                recrawl_requested: false,
                watched_dirs,
                overflows: 0,
                recrawls: 1,
                cookies_synced: 0,
                settled_batches: 0,
                closed: false,
            }),
            Condvar::new(),
        ));

        let shutdown = Arc::new(AtomicBool::new(false));
        let t_root = canonical.clone();
        let t_state = state.clone();
        let t_shutdown = shutdown.clone();
        let t_cfg = cfg.clone();

        let worker = thread::Builder::new()
            .name(format!("cinch-watch-{seq}"))
            .spawn(move || {
                watcher_loop(t_root, t_cfg, matcher, driver, t_state, t_shutdown);
            })
            .map_err(|e| format!("failed to spawn watcher thread: {e}"))?;

        Ok(Self {
            root: canonical,
            backend_name,
            event_driven,
            state,
            shutdown,
            wake,
            worker: Some(worker),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend_name
    }

    pub fn clock(&self) -> String {
        let guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.format_clock()
    }

    /// Watchman cookie synchronization barrier: writes & deletes a unique hidden
    /// cookie in the watched root and blocks until the kernel notification thread
    /// processes that exact cookie (or performs an explicit recrawl on poll/timeout).
    pub fn sync(&self, timeout_ms: u64) -> Result<String, String> {
        let timeout_ms = timeout_ms.max(50);
        if !self.event_driven {
            return self.recrawl();
        }
        let seq = NEXT_COOKIE_SEQ.fetch_add(1, Ordering::Relaxed);
        let cookie_name = format!("{COOKIE_PREFIX}{}-{seq}", std::process::id());
        let cookie_path = self.root.join(&cookie_name);

        // Create and immediately unlink the cookie file so the kernel delivers
        // its events strictly AFTER every prior FS operation in the queue.
        let _ = fs::File::create(&cookie_path)
            .map_err(|e| format!("failed to create watch sync cookie: {e}"))?;
        let _ = fs::remove_file(&cookie_path);

        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let mut guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if guard.observed_cookies.remove(&cookie_name) {
                guard.cookies_synced += 1;
                return Ok(guard.format_clock());
            }
            if guard.closed {
                return Err("watcher closed during sync".to_string());
            }
            let now = Instant::now();
            if now >= deadline {
                // Fallback: force a synchronous recrawl so sync never returns stale data.
                drop(guard);
                return self.recrawl();
            }
            let wait_for = deadline.saturating_duration_since(now);
            let (next, _) = self
                .state
                .1
                .wait_timeout(guard, wait_for)
                .unwrap_or_else(|e| e.into_inner());
            guard = next;
        }
    }

    /// Force an immediate full recrawl on the watcher thread and return the new clock.
    pub fn recrawl(&self) -> Result<String, String> {
        let target_recrawls = {
            let mut guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
            if guard.closed {
                return Err("watcher closed".to_string());
            }
            guard.recrawl_requested = true;
            guard.recrawls + 1
        };
        self.wake.wake();

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        while guard.recrawls < target_recrawls && !guard.closed {
            let now = Instant::now();
            if now >= deadline {
                return Err("recrawl timed out".to_string());
            }
            let (next, _) = self
                .state
                .1
                .wait_timeout(guard, deadline.saturating_duration_since(now))
                .unwrap_or_else(|e| e.into_inner());
            guard = next;
        }
        Ok(guard.format_clock())
    }

    /// Watchman `state-enter`: defers `wait_since` deliveries while `name` is active.
    pub fn state_enter(&self, name: &str) {
        let mut guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        *guard.active_states.entry(name.to_string()).or_insert(0) += 1;
    }

    /// Watchman `state-leave`: releases a state hold and wakes deferred waiters.
    pub fn state_leave(&self, name: &str) {
        let mut guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = guard.active_states.get_mut(name) {
            if *count <= 1 {
                guard.active_states.remove(name);
            } else {
                *count -= 1;
            }
        }
        self.state.1.notify_all();
    }

    /// Non-blocking Watchman `since` query against the indexed file tree.
    pub fn query_since(&self, since: &str, expr: &WatchExpr) -> QueryResult {
        let guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        build_query_result(&self.root, &guard, since, expr)
    }

    /// Blocking Watchman subscription wait: blocks on the watcher's `Condvar`
    /// (zero CPU spin) until:
    /// 1. No deferred states are active (`state-enter` / `state-leave`), AND
    /// 2. At least one event matching `expr` occurs after `since` (or a fresh
    ///    instance recrawl occurred).
    /// Returns `Ok(None)` if `timeout_ms` expires with no matching changes.
    pub fn wait_since(
        &self,
        since: &str,
        expr: &WatchExpr,
        timeout_ms: Option<u64>,
    ) -> Result<Option<QueryResult>, String> {
        let deadline = timeout_ms.map(|ms| Instant::now() + Duration::from_millis(ms));
        let mut guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if guard.closed {
                return Err("watcher closed".to_string());
            }
            if guard.active_states.is_empty() {
                let res = build_query_result(&self.root, &guard, since, expr);
                if res.is_fresh_instance || !res.events.is_empty() {
                    return Ok(Some(res));
                }
            }
            match deadline {
                Some(dl) => {
                    let now = Instant::now();
                    if now >= dl {
                        return Ok(None);
                    }
                    let (next, _) = self
                        .state
                        .1
                        .wait_timeout(guard, dl.saturating_duration_since(now))
                        .unwrap_or_else(|e| e.into_inner());
                    guard = next;
                }
                None => {
                    guard = self
                        .state
                        .1
                        .wait(guard)
                        .unwrap_or_else(|e| e.into_inner());
                }
            }
        }
    }

    pub fn stats(&self) -> WatchStats {
        let guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut indexed_files = 0usize;
        let mut tombstones = 0usize;
        for entry in guard.entries.values() {
            if entry.exists {
                indexed_files += 1;
            } else {
                tombstones += 1;
            }
        }
        WatchStats {
            root: self.root.display().to_string(),
            backend: self.backend_name.to_string(),
            clock: guard.format_clock(),
            watched_dirs: guard.watched_dirs,
            indexed_files,
            tombstones,
            clock_ticks: guard.tick,
            overflows: guard.overflows,
            recrawls: guard.recrawls,
            cookies_synced: guard.cookies_synced,
            settled_batches: guard.settled_batches,
            active_states: guard.active_states.keys().cloned().collect(),
        }
    }

    pub fn close(&mut self) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        {
            let mut guard = self.state.0.lock().unwrap_or_else(|e| e.into_inner());
            guard.closed = true;
            self.state.1.notify_all();
        }
        self.wake.wake();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.close();
    }
}

fn build_query_result(
    root: &Path,
    state: &SharedState,
    since: &str,
    expr: &WatchExpr,
) -> QueryResult {
    let clock = state.format_clock();
    match state.parse_since(since) {
        None => {
            // Fresh instance: return all currently existing matching files.
            let mut events = Vec::new();
            for entry in state.entries.values() {
                if entry.exists && expr.matches(entry) {
                    events.push(entry_to_event(root, entry));
                }
            }
            QueryResult {
                clock,
                is_fresh_instance: true,
                events,
            }
        }
        Some(since_tick) => {
            let mut events = Vec::new();
            for entry in state.entries.values() {
                if entry.oclock > since_tick && expr.matches(entry) {
                    events.push(entry_to_event(root, entry));
                }
            }
            QueryResult {
                clock,
                is_fresh_instance: false,
                events,
            }
        }
    }
}

fn entry_to_event(root: &Path, e: &FileEntry) -> WatchEvent {
    WatchEvent {
        rel_path: e.rel_path.clone(),
        abs_path: root.join(&e.rel_path),
        exists: e.exists,
        is_dir: e.is_dir,
        size: e.size,
        content_hash: e.content_hash,
        kind: e.last_kind,
        cclock: e.cclock,
        oclock: e.oclock,
    }
}

// ---------------------------------------------------------------------------
// Background Watcher Loop (Settle Debouncer + Reconciler + Cookie Barrier)
// ---------------------------------------------------------------------------

fn watcher_loop<D: OsWatchDriver>(
    root: PathBuf,
    cfg: WatchConfig,
    matcher: IgnoreMatcher,
    mut driver: D,
    state: Arc<(Mutex<SharedState>, Condvar)>,
    shutdown: Arc<AtomicBool>,
) {
    let mut raw_events = Vec::with_capacity(64);
    let mut dirty_paths: BTreeSet<String> = BTreeSet::new();
    let mut dirty_dirs: BTreeSet<String> = BTreeSet::new();
    let mut pending_cookies: Vec<String> = Vec::new();
    let mut overflow_seen = false;
    let mut first_dirty_at: Option<Instant> = None;
    let mut settle_deadline: Option<Instant> = None;

    while !shutdown.load(Ordering::SeqCst) {
        let recrawl_now = {
            let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
            guard.recrawl_requested
        };

        if recrawl_now || overflow_seen {
            let is_overflow = overflow_seen;
            overflow_seen = false;
            dirty_paths.clear();
            dirty_dirs.clear();
            first_dirty_at = None;
            settle_deadline = None;
            reconcile_full_recrawl(&root, &cfg, &matcher, &mut driver, &state, is_overflow);
            if !pending_cookies.is_empty() {
                let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
                for c in pending_cookies.drain(..) {
                    guard.observed_cookies.insert(c);
                }
                state.1.notify_all();
            }
            continue;
        }

        // Compute how long to block in the OS kernel wait.
        let wait_ms = if !pending_cookies.is_empty() {
            // A cookie barrier is waiting — flush immediately once kernel buffer is drained!
            Some(0)
        } else if let Some(dl) = settle_deadline {
            let now = Instant::now();
            if now >= dl {
                Some(0)
            } else {
                Some(dl.saturating_duration_since(now).as_millis().max(1) as u64)
            }
        } else {
            None
        };

        raw_events.clear();
        if driver.wait_events(wait_ms, &mut raw_events).is_err() {
            thread::sleep(Duration::from_millis(10));
            continue;
        }

        if shutdown.load(Ordering::SeqCst) {
            break;
        }

        let now = Instant::now();
        let mut got_fs_event = false;
        for ev in raw_events.drain(..) {
            match ev {
                RawOsEvent::CookieObserved(name) => {
                    pending_cookies.push(name);
                }
                RawOsEvent::Overflow => {
                    overflow_seen = true;
                }
                RawOsEvent::Wakeup => {}
                RawOsEvent::PathTouched { rel_path, is_dir } => {
                    let clean = normalize_rel(&rel_path);
                    if !clean.is_empty() && !matcher.is_ignored(&clean) {
                        if is_dir {
                            dirty_dirs.insert(clean.clone());
                        }
                        dirty_paths.insert(clean);
                        got_fs_event = true;
                    }
                }
                RawOsEvent::DirChanged { rel_dir } => {
                    let clean = normalize_rel(&rel_dir);
                    if clean.is_empty() || !matcher.is_ignored(&clean) {
                        dirty_dirs.insert(clean);
                        got_fs_event = true;
                    }
                }
                RawOsEvent::Renamed {
                    from_rel,
                    to_rel,
                    is_dir,
                } => {
                    let from_c = normalize_rel(&from_rel);
                    let to_c = normalize_rel(&to_rel);
                    if is_dir && !from_c.is_empty() && !to_c.is_empty() {
                        driver.rename_dir(&from_c, &to_c);
                    }
                    if !from_c.is_empty() && !matcher.is_ignored(&from_c) {
                        dirty_paths.insert(from_c.clone());
                        if is_dir {
                            dirty_dirs.insert(from_c);
                        }
                        got_fs_event = true;
                    }
                    if !to_c.is_empty() && !matcher.is_ignored(&to_c) {
                        dirty_paths.insert(to_c.clone());
                        if is_dir {
                            dirty_dirs.insert(to_c);
                        }
                        got_fs_event = true;
                    }
                }
            }
        }

        if got_fs_event {
            let first = *first_dirty_at.get_or_insert(now);
            let max_dl = first + Duration::from_millis(cfg.max_settle_ms);
            let next_dl = now + Duration::from_millis(cfg.settle_ms);
            settle_deadline = Some(next_dl.min(max_dl));
        }

        let should_flush = (!pending_cookies.is_empty())
            || settle_deadline.is_some_and(|dl| Instant::now() >= dl);

        if should_flush {
            if !dirty_paths.is_empty() || !dirty_dirs.is_empty() {
                reconcile_dirty(
                    &root,
                    &cfg,
                    &matcher,
                    &mut driver,
                    &state,
                    &mut dirty_paths,
                    &mut dirty_dirs,
                );
            }
            first_dirty_at = None;
            settle_deadline = None;
            if !pending_cookies.is_empty() {
                let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
                for c in pending_cookies.drain(..) {
                    guard.observed_cookies.insert(c);
                }
                state.1.notify_all();
            }
        }
    }
}

fn reconcile_dirty<D: OsWatchDriver>(
    root: &Path,
    cfg: &WatchConfig,
    matcher: &IgnoreMatcher,
    driver: &mut D,
    state: &Arc<(Mutex<SharedState>, Condvar)>,
    dirty_paths: &mut BTreeSet<String>,
    dirty_dirs: &mut BTreeSet<String>,
) {
    // Expand any dirty directories by crawling their current contents and adding
    // watches for any new subdirectories (eliminating the mkdir+create race).
    let dirs_to_scan: Vec<String> = std::mem::take(dirty_dirs).into_iter().collect();
    let mut expanded_paths: BTreeSet<String> = std::mem::take(dirty_paths);
    let mut scanned_dir_prefixes: Vec<String> = Vec::new();

    for rel_dir in dirs_to_scan {
        let abs_dir = if rel_dir.is_empty() {
            root.to_path_buf()
        } else {
            root.join(&rel_dir)
        };
        if abs_dir.is_dir() {
            let mut discovered = Vec::new();
            collect_tree_and_watch(&abs_dir, &rel_dir, matcher, driver, &mut discovered);
            for p in discovered {
                expanded_paths.insert(p);
            }
            scanned_dir_prefixes.push(rel_dir);
        } else if !rel_dir.is_empty() {
            driver.remove_dir(&rel_dir);
            expanded_paths.insert(rel_dir.clone());
            scanned_dir_prefixes.push(rel_dir);
        }
    }

    // Also probe any single dirty path that turned out to be a new directory.
    let single_paths: Vec<String> = expanded_paths.iter().cloned().collect();
    for rel in single_paths {
        let abs = root.join(&rel);
        if abs.is_dir() && !matcher.is_ignored(&rel) {
            let mut discovered = Vec::new();
            collect_tree_and_watch(&abs, &rel, matcher, driver, &mut discovered);
            for p in discovered {
                expanded_paths.insert(p);
            }
            scanned_dir_prefixes.push(rel);
        }
    }

    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());

    // Include previously indexed entries under any scanned/deleted directory so
    // deletions inside renamed/removed directories are detected.
    if !scanned_dir_prefixes.is_empty() {
        let existing_keys: Vec<String> = guard.entries.keys().cloned().collect();
        for key in existing_keys {
            for prefix in &scanned_dir_prefixes {
                if prefix.is_empty()
                    || key == *prefix
                    || key
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
                {
                    expanded_paths.insert(key.clone());
                    break;
                }
            }
        }
    }

    let next_tick = guard.tick + 1;
    let mut changed_any = false;

    for rel in expanded_paths {
        if rel.is_empty() || matcher.is_ignored(&rel) {
            continue;
        }
        let abs = root.join(&rel);
        if reconcile_one_path(&abs, &rel, cfg, driver, &mut guard.entries, next_tick) {
            changed_any = true;
        }
    }
    guard.watched_dirs = driver.watched_dir_count();

    if changed_any {
        guard.tick = next_tick;
        guard.settled_batches += 1;
        state.1.notify_all();
    }
}

fn reconcile_full_recrawl<D: OsWatchDriver>(
    root: &Path,
    cfg: &WatchConfig,
    matcher: &IgnoreMatcher,
    driver: &mut D,
    state: &Arc<(Mutex<SharedState>, Condvar)>,
    is_overflow: bool,
) {
    let mut fresh_paths = Vec::new();
    collect_tree_and_watch(root, "", matcher, driver, &mut fresh_paths);
    let mut all_paths: BTreeSet<String> = fresh_paths.into_iter().collect();

    let mut guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    guard.recrawl_requested = false;
    guard.recrawls += 1;
    if is_overflow {
        guard.overflows += 1;
    }

    for k in guard.entries.keys() {
        all_paths.insert(k.clone());
    }

    let next_tick = guard.tick + 1;
    let mut changed_any = false;
    for rel in all_paths {
        if rel.is_empty() || matcher.is_ignored(&rel) {
            continue;
        }
        let abs = root.join(&rel);
        if reconcile_one_path(&abs, &rel, cfg, driver, &mut guard.entries, next_tick) {
            changed_any = true;
        }
    }
    guard.watched_dirs = driver.watched_dir_count();

    if is_overflow {
        guard.tick = next_tick;
        guard.fresh_before_tick = next_tick;
        guard.settled_batches += 1;
        state.1.notify_all();
    } else if changed_any {
        guard.tick = next_tick;
        guard.settled_batches += 1;
        state.1.notify_all();
    } else {
        state.1.notify_all();
    }
}

fn watched_metadata<D: OsWatchDriver>(
    abs: &Path,
    rel: &str,
    driver: &mut D,
) -> std::io::Result<fs::Metadata> {
    let metadata = fs::symlink_metadata(abs);
    if driver.update_file_watch(abs, rel, metadata.as_ref().ok()) {
        return fs::symlink_metadata(abs);
    }
    metadata
}

fn reconcile_one_path<D: OsWatchDriver>(
    abs: &Path,
    rel: &str,
    cfg: &WatchConfig,
    driver: &mut D,
    entries: &mut BTreeMap<String, FileEntry>,
    next_tick: u64,
) -> bool {
    match watched_metadata(abs, rel, driver) {
        Ok(meta) => {
            let is_dir = meta.is_dir();
            let size = if is_dir { 0 } else { meta.len() };
            let (mtime_ns, ctime_ns, ino) = extract_meta_times(&meta);
            let content_hash = if is_dir {
                0
            } else {
                hash_file_contents(abs, size, mtime_ns)
            };

            match entries.get_mut(rel) {
                Some(prev) => {
                    if !prev.exists {
                        // Recreated after tombstone.
                        prev.exists = true;
                        prev.is_dir = is_dir;
                        prev.size = size;
                        prev.mtime_ns = mtime_ns;
                        prev.ctime_ns = ctime_ns;
                        prev.ino = ino;
                        prev.content_hash = content_hash;
                        prev.cclock = next_tick;
                        prev.oclock = next_tick;
                        prev.last_kind = ChangeKind::Created;
                        return true;
                    }
                    let type_changed = prev.is_dir != is_dir;
                    let content_changed = !is_dir
                        && (prev.size != size || prev.content_hash != content_hash);
                    let meta_changed = prev.mtime_ns != mtime_ns
                        || prev.ctime_ns != ctime_ns
                        || prev.ino != ino;

                    if type_changed || content_changed {
                        prev.is_dir = is_dir;
                        prev.size = size;
                        prev.mtime_ns = mtime_ns;
                        prev.ctime_ns = ctime_ns;
                        prev.ino = ino;
                        prev.content_hash = content_hash;
                        prev.oclock = next_tick;
                        prev.last_kind = ChangeKind::Modified;
                        true
                    } else if meta_changed && !cfg.ignore_unchanged_content && !is_dir {
                        prev.mtime_ns = mtime_ns;
                        prev.ctime_ns = ctime_ns;
                        prev.ino = ino;
                        prev.oclock = next_tick;
                        prev.last_kind = ChangeKind::MetadataChanged;
                        true
                    } else {
                        // Update cached mtime/ino silently so future checks stay fast.
                        prev.mtime_ns = mtime_ns;
                        prev.ctime_ns = ctime_ns;
                        prev.ino = ino;
                        false
                    }
                }
                None => {
                    entries.insert(
                        rel.to_string(),
                        FileEntry {
                            rel_path: rel.to_string(),
                            exists: true,
                            is_dir,
                            size,
                            mtime_ns,
                            ctime_ns,
                            ino,
                            content_hash,
                            cclock: next_tick,
                            oclock: next_tick,
                            last_kind: ChangeKind::Created,
                        },
                    );
                    true
                }
            }
        }
        Err(_) => {
            if let Some(prev) = entries.get_mut(rel) {
                if prev.exists {
                    prev.exists = false;
                    prev.size = 0;
                    prev.content_hash = 0;
                    prev.oclock = next_tick;
                    prev.last_kind = ChangeKind::Deleted;
                    return true;
                }
            }
            false
        }
    }
}

fn crawl_and_watch_dir<D: OsWatchDriver>(
    abs_dir: &Path,
    rel_dir: &str,
    matcher: &IgnoreMatcher,
    driver: &mut D,
    entries: &mut BTreeMap<String, FileEntry>,
    initial_tick: u64,
) -> Result<(), String> {
    // Watch directory BEFORE reading its entries so any concurrent create is
    // captured in the kernel queue (classic Watchman ordering invariant!).
    let _ = driver.add_dir(abs_dir, rel_dir);

    let read = match fs::read_dir(abs_dir) {
        Ok(rd) => rd,
        Err(_) => return Ok(()),
    };

    for item in read.flatten() {
        let name = match item.file_name().into_string() {
            Ok(s) => s,
            Err(_) => continue,
        };
        let rel = if rel_dir.is_empty() {
            name
        } else {
            format!("{rel_dir}/{name}")
        };
        if matcher.is_ignored(&rel) {
            continue;
        }
        let abs = item.path();
        let meta = match watched_metadata(&abs, &rel, driver) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let size = if is_dir { 0 } else { meta.len() };
        let (mtime_ns, ctime_ns, ino) = extract_meta_times(&meta);
        let content_hash = if is_dir {
            0
        } else {
            hash_file_contents(&abs, size, mtime_ns)
        };
        entries.insert(
            rel.clone(),
            FileEntry {
                rel_path: rel.clone(),
                exists: true,
                is_dir,
                size,
                mtime_ns,
                ctime_ns,
                ino,
                content_hash,
                cclock: initial_tick,
                oclock: initial_tick,
                last_kind: ChangeKind::Created,
            },
        );
        if is_dir && !meta.file_type().is_symlink() {
            crawl_and_watch_dir(&abs, &rel, matcher, driver, entries, initial_tick)?;
        }
    }
    Ok(())
}

fn collect_tree_and_watch<D: OsWatchDriver>(
    abs_dir: &Path,
    rel_dir: &str,
    matcher: &IgnoreMatcher,
    driver: &mut D,
    out: &mut Vec<String>,
) {
    let _ = driver.add_dir(abs_dir, rel_dir);
    let read = match fs::read_dir(abs_dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    for item in read.flatten() {
        let name = match item.file_name().into_string() {
            Ok(s) => s,
            Err(_) => continue,
        };
        let rel = if rel_dir.is_empty() {
            name
        } else {
            format!("{rel_dir}/{name}")
        };
        if matcher.is_ignored(&rel) {
            continue;
        }
        let abs = item.path();
        let meta = match fs::symlink_metadata(&abs) {
            Ok(m) => m,
            Err(_) => continue,
        };
        out.push(rel.clone());
        if meta.is_dir() && !meta.file_type().is_symlink() {
            collect_tree_and_watch(&abs, &rel, matcher, driver, out);
        }
    }
}

fn extract_meta_times(meta: &fs::Metadata) -> (i128, i128, u64) {
    #[cfg(unix)]
    {
        let mtime = i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec());
        let ctime = i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec());
        (mtime, ctime, meta.ino())
    }
    #[cfg(not(unix))]
    {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as i128)
            .unwrap_or(0);
        (mtime, mtime, 0)
    }
}

/// Fast 64-bit FNV-1a content fingerprint for files up to 4 MiB; falls back to
/// hashing `(size, mtime_ns)` for huge binary blobs so watching media trees
/// stays instantaneous.
fn hash_file_contents(abs: &Path, size: u64, mtime_ns: i128) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut h = OFFSET;
    if size > MAX_HASH_BYTES {
        for b in size.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(PRIME);
        }
        for b in mtime_ns.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(PRIME);
        }
        return h;
    }
    let Ok(mut f) = fs::File::open(abs) else {
        return 0;
    };
    let mut buf = [0u8; 8192];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                for &b in &buf[..n] {
                    h ^= u64::from(b);
                    h = h.wrapping_mul(PRIME);
                }
            }
            Err(_) => return 0,
        }
    }
    h
}

pub fn normalize_rel(raw: &str) -> String {
    let mut parts = Vec::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(seg) => {
                if let Some(s) = seg.to_str() {
                    parts.push(s);
                }
            }
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    parts.join("/")
}

// ---------------------------------------------------------------------------
// Glob Matcher (supports **, *, ?, [abc], [a-z], [!abc])
// ---------------------------------------------------------------------------

pub fn glob_matches(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    glob_rec(&p, &t)
}

fn glob_rec(p: &[char], t: &[char]) -> bool {
    let mut pi = 0;
    let mut ti = 0;
    while pi < p.len() {
        match p[pi] {
            '*' => {
                if pi + 1 < p.len() && p[pi + 1] == '*' {
                    // `**`: matches zero or more path segments (including `/`).
                    let mut next_pi = pi + 2;
                    if next_pi < p.len() && p[next_pi] == '/' {
                        // Allow `**/foo` to match `foo` at root as well as `a/b/foo`.
                        if glob_rec(&p[next_pi + 1..], &t[ti..]) {
                            return true;
                        }
                        next_pi += 1;
                    } else if next_pi == p.len() {
                        return true;
                    }
                    for k in ti..=t.len() {
                        if k == ti || (k > 0 && t[k - 1] == '/') {
                            if glob_rec(&p[next_pi..], &t[k..]) {
                                return true;
                            }
                        }
                    }
                    return false;
                } else {
                    // Single `*`: matches any sequence of non-`/` chars.
                    let next_pi = pi + 1;
                    for k in ti..=t.len() {
                        if k > ti && t[k - 1] == '/' {
                            break;
                        }
                        if glob_rec(&p[next_pi..], &t[k..]) {
                            return true;
                        }
                    }
                    return false;
                }
            }
            '?' => {
                if ti < t.len() && t[ti] != '/' {
                    pi += 1;
                    ti += 1;
                } else {
                    return false;
                }
            }
            '[' => {
                if ti >= t.len() || t[ti] == '/' {
                    return false;
                }
                if let Some((matched, end_idx)) = match_char_class(&p[pi + 1..], t[ti]) {
                    if matched {
                        pi = pi + 1 + end_idx + 1;
                        ti += 1;
                    } else {
                        return false;
                    }
                } else if t[ti] == '[' {
                    pi += 1;
                    ti += 1;
                } else {
                    return false;
                }
            }
            c => {
                if ti < t.len() && t[ti] == c {
                    pi += 1;
                    ti += 1;
                } else {
                    return false;
                }
            }
        }
    }
    ti == t.len()
}

fn match_char_class(slice: &[char], ch: char) -> Option<(bool, usize)> {
    let mut i = 0;
    let negated = if slice.first() == Some(&'!') || slice.first() == Some(&'^') {
        i = 1;
        true
    } else {
        false
    };
    let mut matched = false;
    while i < slice.len() {
        if slice[i] == ']' {
            return Some((if negated { !matched } else { matched }, i));
        }
        if i + 2 < slice.len() && slice[i + 1] == '-' && slice[i + 2] != ']' {
            if slice[i] <= ch && ch <= slice[i + 2] {
                matched = true;
            }
            i += 3;
        } else {
            if slice[i] == ch {
                matched = true;
            }
            i += 1;
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Minimal Zero-Dependency JSON Helpers (for .watchmanconfig & FFI filters)
// ---------------------------------------------------------------------------

pub fn json_escape_into(s: &str, out: &mut String) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}

fn json_find_top_level_value<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let bytes = json.as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;
    while i < bytes.len() {
        match bytes[i] {
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                depth -= 1;
                i += 1;
            }
            b'"' => {
                let start = i + 1;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                    } else if bytes[i] == b'"' {
                        break;
                    } else {
                        i += 1;
                    }
                }
                let end = i;
                if i < bytes.len() {
                    i += 1;
                }
                if depth == 1 && &json[start..end] == key {
                    let mut j = i;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b':' {
                        j += 1;
                        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        return Some(&json[j..]);
                    }
                }
            }
            _ => i += 1,
        }
    }
    None
}

fn json_parse_string_prefix(s: &str) -> Option<(String, &str)> {
    if !s.starts_with('"') {
        return None;
    }
    let bytes = s.as_bytes();
    let mut i = 1usize;
    let mut out = String::new();
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((out, &s[i + 1..])),
            b'\\' if i + 1 < bytes.len() => {
                match bytes[i + 1] {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    other => out.push(other as char),
                }
                i += 2;
            }
            _ => {
                let ch = s[i..].chars().next()?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    None
}

fn json_get_string(json: &str, key: &str) -> Option<String> {
    let val = json_find_top_level_value(json, key)?;
    json_parse_string_prefix(val).map(|(s, _)| s)
}

fn json_get_u64(json: &str, key: &str) -> Option<u64> {
    let val = json_find_top_level_value(json, key)?;
    let end = val
        .bytes()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if end == 0 {
        return None;
    }
    val[..end].parse::<u64>().ok()
}

fn json_get_bool(json: &str, key: &str) -> Option<bool> {
    let val = json_find_top_level_value(json, key)?;
    if val.starts_with("true") {
        Some(true)
    } else if val.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_get_string_array(json: &str, key: &str) -> Option<Vec<String>> {
    let mut val = json_find_top_level_value(json, key)?;
    if !val.starts_with('[') {
        return None;
    }
    val = &val[1..];
    let mut items = Vec::new();
    loop {
        val = val.trim_start();
        if val.starts_with(']') {
            return Some(items);
        }
        let (item, rest) = json_parse_string_prefix(val)?;
        items.push(item);
        val = rest.trim_start();
        if let Some(after) = val.strip_prefix(',') {
            val = after;
        } else if val.starts_with(']') {
            return Some(items);
        } else {
            return None;
        }
    }
}

// ---------------------------------------------------------------------------
// Rename Correlation Helper (used by Linux inotify driver)
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct PendingMoves {
    by_cookie: HashMap<u32, (String, bool, Instant)>,
}

impl PendingMoves {
    pub fn record_from(&mut self, cookie: u32, rel_path: String, is_dir: bool) {
        if cookie != 0 {
            self.by_cookie
                .insert(cookie, (rel_path, is_dir, Instant::now()));
        }
    }

    pub fn take_to(&mut self, cookie: u32) -> Option<(String, bool)> {
        if cookie == 0 {
            return None;
        }
        self.by_cookie.remove(&cookie).map(|(p, d, _)| (p, d))
    }

    pub fn expire_stale(&mut self, max_age: Duration, out: &mut Vec<RawOsEvent>) {
        let now = Instant::now();
        let mut stale = Vec::new();
        for (&cookie, (_, _, ts)) in &self.by_cookie {
            if now.saturating_duration_since(*ts) >= max_age {
                stale.push(cookie);
            }
        }
        for cookie in stale {
            if let Some((rel_path, is_dir, _)) = self.by_cookie.remove(&cookie) {
                out.push(RawOsEvent::PathTouched { rel_path, is_dir });
            }
        }
    }
}
