//! The checked base library cache.
//!
//! Every `cinch check`, `build` and `run` checks the base library (the
//! `cinch/base` package, `seed/prelude`) before the program. When the
//! program stays out of the base's own checking, the checker checks the
//! base on its own first (`check::with_base_cache`), and this module keeps
//! the resulting checker state between invocations: an entry is the
//! encoded state (`crate::snap`) under a key that names everything the
//! state depends on, so a later check with the same key starts from the
//! entry instead of the base sources. The first check to finish the base
//! modules' native declaration tables rewrites the entry with them beside
//! the state, so later checks neither encode the base's declarations nor
//! finish their tables.
//!
//! The key is a SHA-256 over:
//!
//! - the base's bytes: the manifest and every module source the facade
//!   reaches, with their paths (`crate::base_artifact::BASE_DIGEST`); these are what the base
//!   check reads, and hashing bytes rather than a location lets every copy
//!   of one base share entries;
//! - the compiler's identity ([`COMPILER_IDENTITY`]): `CINCH_BUILD_ID` (a
//!   hash of every Rust source of the seed), the package version, the
//!   checkpoint layout version, and the executable's path, size and
//!   modification time, so a rebuilt seed never reads an entry another
//!   build wrote, even when only its profile, dependencies or derive
//!   macros changed;
//! - every `CINCH_*` environment variable except the ones
//!   [`KEY_FREE_VARIABLES`] names and justifies, since the checker reads
//!   several (`CINCH_PRIM_VERIFY`, `CINCH_STAGE_MODE`, `CINCH_SCHEMA_TOOL`
//!   among them);
//! - the checker's own settings for this check
//!   (`check::base_check_config`): the target and build profiles, the
//!   staging mode, and the flags that change what checking the base
//!   records or keeps;
//! - the base modules outside the facade's closure that the program loads
//!   on demand (a deriver such as `meta/derive/eq`, an imported
//!   `text/json/types`), by name and source hash: they depend on the base
//!   alone, so they are checked with it and kept in its entry, one entry
//!   per set of such modules.
//!
//! Entries live in the `base-check` bucket of the shared cache
//! (`CINCH_SHARED_CACHE`, default `~/.cache/cinch-bootstrap`), where
//! `tooling/bootstrap.sh cache status|gc` account for them. The cache is
//! off when `CINCH_SHARED_CACHE` is `0` (or empty, `no`, `off`, `false`,
//! `none`), or when `CINCH_BASE_CACHE` is `0` (or `no`, `off`, `false`).
//! `CINCH_DEBUG_BASE_CACHE=1` reports each hit, miss, store and fallback
//! on stderr.
//!
//! An entry is advisory. A missing, truncated, corrupt or foreign entry is
//! a miss: the base is checked from source and the entry is written again.
//! Writes go to a temporary file in the bucket and are renamed into place,
//! so a reader sees a whole entry or none, and two writers racing on one
//! key each publish a whole entry (the last rename wins; both are valid).
//! Nothing is locked: a process that misses checks the base itself rather
//! than waiting for another.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;

use sha2::{Digest, Sha256};

/// The bucket under the shared cache root.
pub const BUCKET: &str = "base-check";

/// Entry header: the magic (with the entry layout's version), the key in
/// hex, the payload length and the payload checksum.
const MAGIC: &[u8; 10] = b"CINCHBASE\x01";
const KEY_LEN: usize = 64;
const HEADER_LEN: usize = MAGIC.len() + KEY_LEN + 8 + 8;

/// `CINCH_*` variables that do not change how the base is checked, so a
/// key leaves them out. Every other `CINCH_*` variable in the environment
/// is part of the key: a variable the checker reads but this list does not
/// name costs a separate entry, never a wrong one.
///
/// - `CINCH_SHARED_CACHE`, `CINCH_BASE_CACHE`, `CINCH_DEBUG_BASE_CACHE`:
///   this cache's own location, switch and log.
/// - `CINCH_BASE_ARTIFACT`, `CINCH_DEBUG_BASE_ARTIFACT`: whether a build
///   links the base artifact (`crate::base_artifact`), after checking.
/// - `CINCH_BASE`, `CINCH_STDLIB`: where the base is found; its bytes are
///   hashed instead, so two copies of one base share entries.
/// - `CINCH_TRACE_DRIVER_PHASES`, `CINCH_MEM_PROFILE`,
///   `CINCH_DEBUG_QUERY_CACHE`: progress and memory reports on stderr.
/// - `CINCH_NO_QUERY_CACHE`: the build output cache, after checking.
/// - `CINCH_HEAP_LIMIT`, `CINCH_CLANG`, `CINCH_CXX`, `CINCH_WASM_LD`,
///   `CINCH_NODE`, `CINCH_RUNTIME_ARCHIVE`: linking and running the
///   compiled program, after checking.
/// - `CINCH_REGISTRY`, `CINCH_REGISTRY_TOKEN`: fetching packages, before
///   checking; the base comes from disk.
const KEY_FREE_VARIABLES: &[&str] = &[
    "CINCH_SHARED_CACHE",
    "CINCH_BASE_CACHE",
    "CINCH_DEBUG_BASE_CACHE",
    "CINCH_BASE_ARTIFACT",
    "CINCH_DEBUG_BASE_ARTIFACT",
    "CINCH_BASE",
    "CINCH_STDLIB",
    "CINCH_TRACE_DRIVER_PHASES",
    "CINCH_MEM_PROFILE",
    "CINCH_DEBUG_QUERY_CACHE",
    "CINCH_NO_QUERY_CACHE",
    "CINCH_HEAP_LIMIT",
    "CINCH_CLANG",
    "CINCH_CXX",
    "CINCH_WASM_LD",
    "CINCH_NODE",
    "CINCH_RUNTIME_ARCHIVE",
    "CINCH_REGISTRY",
    "CINCH_REGISTRY_TOKEN",
];

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// The cache as one check sees it: the bucket, the key prefix that holds
/// the inputs common to every check in this process, and whether to log.
pub struct Store {
    dir: PathBuf,
    prefix: String,
    debug: bool,
}

fn switched_off(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "" | "0" | "no" | "off" | "false" | "none"
    )
}

/// The shared cache root, resolved as `tooling/bootstrap.sh` resolves it:
/// `CINCH_SHARED_CACHE` (or `None` when it switches the cache off), then
/// `$XDG_CACHE_HOME/cinch-bootstrap`, then `~/.cache/cinch-bootstrap`.
pub fn shared_cache_root() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("CINCH_SHARED_CACHE") {
        if switched_off(&raw) {
            return None;
        }
        return Some(PathBuf::from(raw.trim()));
    }
    for (var, tail) in [("XDG_CACHE_HOME", "cinch-bootstrap"), ("HOME", ".cache/cinch-bootstrap")] {
        if let Ok(dir) = std::env::var(var) {
            if !dir.trim().is_empty() {
                return Some(PathBuf::from(dir.trim()).join(tail));
            }
        }
    }
    None
}

/// The compiler's identity: its source build id (every Rust source it is
/// built from) and the executable's path, size and modification time, so
/// a rebuild from the same sources with another profile, dependency or
/// derive also gets fresh entries. The checkpoint layout follows the
/// compiler, so this is also what keeps an entry readable.
static COMPILER_IDENTITY: LazyLock<String> = LazyLock::new(|| {
    let mut out = format!(
        "version={}\nbuild={}\ncheckpoint={}\n",
        env!("CARGO_PKG_VERSION"),
        env!("CINCH_BUILD_ID"),
        crate::check::BASE_CHECKPOINT_FORMAT,
    );
    if let Ok(exe) = std::env::current_exe() {
        let _ = write!(out, "exe={}\n", exe.display());
        if let Ok(meta) = std::fs::metadata(&exe) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let _ = write!(out, "exe_len={}\nexe_mtime={mtime}\n", meta.len());
        }
    }
    out
});

fn hex(h: Sha256) -> String {
    let mut out = String::with_capacity(KEY_LEN);
    for b in h.finalize() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// A cheap checksum over the payload: it is there to catch a torn or
/// truncated entry, not tampering, and it runs on every hit.
fn checksum(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut words = bytes.chunks_exact(8);
    for word in &mut words {
        let mut buf = [0u8; 8];
        buf.copy_from_slice(word);
        h = (h ^ u64::from_le_bytes(buf)).wrapping_mul(0x0100_0000_01b3).rotate_left(29);
    }
    for &b in words.remainder() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h ^ bytes.len() as u64
}

impl Store {
    /// The cache for a driver check, or `None` when it is switched off or
    /// has no root.
    pub fn for_driver() -> Option<Store> {
        if std::env::var("CINCH_BASE_CACHE").is_ok_and(|v| switched_off(&v)) {
            return None;
        }
        let root = shared_cache_root()?;
        Some(Store::at(&root))
    }

    /// The cache under `root`, whatever the environment says about roots.
    pub fn at(root: &Path) -> Store {
        let mut h = Sha256::new();
        h.update(COMPILER_IDENTITY.as_bytes());
        h.update(b"base\0");
        h.update(crate::base_artifact::BASE_DIGEST.as_bytes());
        let mut vars: Vec<(String, String)> = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.to_string_lossy().into_owned())))
            .filter(|(k, _)| k.starts_with("CINCH_") && !KEY_FREE_VARIABLES.contains(&k.as_str()))
            .collect();
        vars.sort();
        for (k, v) in vars {
            h.update(b"env\0");
            h.update(k.as_bytes());
            h.update(b"=");
            h.update(v.as_bytes());
            h.update(b"\n");
        }
        Store {
            dir: root.join(BUCKET),
            prefix: hex(h),
            debug: std::env::var_os("CINCH_DEBUG_BASE_CACHE").is_some(),
        }
    }

    /// The key for one check: this store's prefix and the checker's own
    /// settings (`check::base_check_config`).
    pub fn key(&self, config: &str) -> String {
        let mut h = Sha256::new();
        h.update(self.prefix.as_bytes());
        h.update(b"\0");
        h.update(config.as_bytes());
        hex(h)
    }

    pub fn entry_path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.snap"))
    }

    /// Report a cache event when `CINCH_DEBUG_BASE_CACHE` is set.
    pub fn note(&self, message: &str) {
        if self.debug {
            eprintln!("cinch: base cache: {message}");
        }
    }

    /// The payload stored under `key`, or `None` (with the reason noted)
    /// when there is no whole, matching entry.
    pub fn load(&self, key: &str) -> Option<Vec<u8>> {
        let path = self.entry_path(key);
        let mut bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(_) => {
                self.note(&format!("miss {key}"));
                return None;
            }
        };
        if let Err(reason) = Self::verify(&bytes, key) {
            self.note(&format!("entry {key} is {reason}; checking the base from source"));
            return None;
        }
        // Least recently used entries go first in `cache gc`.
        if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&path) {
            let _ = file.set_modified(std::time::SystemTime::now());
        }
        bytes.drain(..HEADER_LEN);
        Some(bytes)
    }

    fn verify(bytes: &[u8], key: &str) -> Result<(), &'static str> {
        if bytes.len() < HEADER_LEN {
            return Err("truncated");
        }
        let (magic, rest) = bytes.split_at(MAGIC.len());
        if magic != MAGIC {
            return Err("not a base cache entry of this layout");
        }
        let (stored_key, rest) = rest.split_at(KEY_LEN);
        if stored_key != key.as_bytes() {
            return Err("for another key");
        }
        let (len, rest) = rest.split_at(8);
        let (sum, payload) = rest.split_at(8);
        let len = u64::from_le_bytes(len.try_into().expect("eight bytes"));
        if len != payload.len() as u64 {
            return Err("truncated");
        }
        if u64::from_le_bytes(sum.try_into().expect("eight bytes")) != checksum(payload) {
            return Err("corrupt");
        }
        Ok(())
    }

    /// Publish `payload` under `key`: written beside the entry and renamed
    /// into place. A failure leaves no entry and is only noted.
    pub fn save(&self, key: &str, payload: &[u8]) {
        let path = self.entry_path(key);
        let tmp = self.dir.join(format!(
            "{key}.snap.{}.{}.tmp",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| -> std::io::Result<()> {
            std::fs::create_dir_all(&self.dir)?;
            let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
            out.extend_from_slice(MAGIC);
            out.extend_from_slice(key.as_bytes());
            out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
            out.extend_from_slice(&checksum(payload).to_le_bytes());
            out.extend_from_slice(payload);
            std::fs::write(&tmp, &out)?;
            std::fs::rename(&tmp, &path)
        })();
        match result {
            Ok(()) => self.note(&format!("stored {key} ({} bytes)", payload.len())),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                self.note(&format!("could not store {key}: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_round_trip_and_damaged_ones_are_misses() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::at(root.path());
        let key = store.key("config");
        assert!(store.load(&key).is_none());
        store.save(&key, b"payload bytes");
        assert_eq!(store.load(&key).as_deref(), Some(&b"payload bytes"[..]));
        let other = store.key("other config");
        assert_ne!(key, other);
        assert!(store.load(&other).is_none());
        let path = store.entry_path(&key);
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() - 1]).unwrap();
        assert!(store.load(&key).is_none());
        let mut flipped = whole.clone();
        *flipped.last_mut().unwrap() ^= 1;
        std::fs::write(&path, &flipped).unwrap();
        assert!(store.load(&key).is_none());
        store.save(&key, b"payload bytes");
        assert_eq!(store.load(&key).as_deref(), Some(&b"payload bytes"[..]));
    }
}
